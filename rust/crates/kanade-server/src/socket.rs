//! DLL・アドオンとつなぐ口（Kotlin の `SocketServer`）。AF_UNIX のソケット（Windows 10 1803 以降は Winsock でも使える）。
//!
//! つなぎごとに読みのスレッド（行を切って [`Host::on_line`]）と書きのスレッド（待ち行列から socket へ）を持つ。
//! [`Client::send`] は host の錠の中で呼ばれるので、待ち行列に積むだけで待たない。待ち行列があふれる・書けなくなったつなぎは切る
//! （Kotlin は錠を持ったまま書くので、固まったつなぎが全体を止めうる。それは写さない）。切ると読みのスレッドが終わり、`disconnected` が呼ばれる。

use kanade_host::protocol::LineReader;
use kanade_host::{Client, Host};
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
pub use uds_windows::{UnixListener, UnixStream};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 書きの待ち行列の上限（行の塊の数）。超えたらつなぎを切る
const QUEUE: usize = 4096;

/// そのソケットで、ほかのエンジンが待っているか
pub fn is_alive(path: &Path) -> bool {
    path.exists() && UnixStream::connect(path).is_ok()
}

/// 既定のソケットの場所。Windows は `%USERPROFILE%\.kanade\engine.sock`、macOS は `~/Library/Application Support/Kanade/engine.sock`、
/// ほかは `$XDG_RUNTIME_DIR/kanade-engine.sock`（AppData に置かない理由は Kotlin の `SocketServer.defaultPath`）
pub fn default_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    if std::env::var_os("LOCALAPPDATA").is_some() {
        return home.join(".kanade").join("engine.sock");
    }
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/Kanade/engine.sock");
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    runtime.join("kanade-engine.sock")
}

struct SocketClient {
    id: u32,
    tx: SyncSender<Vec<u8>>,
    stream: UnixStream,
    log: Log,
}

impl SocketClient {
    fn cut(&self, why: &str) {
        (self.log)(&format!("client {}: {why}", self.id));
        let _ = self.stream_shutdown();
    }
    fn stream_shutdown(&self) -> std::io::Result<()> {
        #[cfg(unix)]
        return self.stream.shutdown(std::net::Shutdown::Both);
        #[cfg(windows)]
        return self.stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Client for SocketClient {
    fn id(&self) -> u32 {
        self.id
    }
    fn send(&self, lines: Vec<String>) {
        let mut bytes = Vec::new();
        for l in &lines {
            bytes.extend_from_slice(l.as_bytes());
            bytes.push(b'\n');
        }
        match self.tx.try_send(bytes) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.cut("書きの待ち行列があふれた。切る"),
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

pub struct SocketServer {
    path: PathBuf,
    host: Arc<Host>,
    log: Log,
    ids: Arc<AtomicU32>,
    /// 試験が止めるための、待ち受けの口の控え
    listener: Mutex<Option<UnixListener>>,
}

impl SocketServer {
    pub fn new(path: PathBuf, host: Arc<Host>, log: Log) -> Self {
        SocketServer { path, host, log, ids: Arc::new(AtomicU32::new(0)), listener: Mutex::new(None) }
    }

    /// 待ち受けを始める（受けのスレッドを起こして返る）。別のエンジンがもう動いていれば `Ok(false)`
    pub fn start(&self) -> std::io::Result<bool> {
        if self.path.exists() {
            if is_alive(&self.path) {
                return Ok(false);
            }
            std::fs::remove_file(&self.path)?;
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let listener = UnixListener::bind(&self.path)?;
        if cfg!(windows) {
            allow_app_containers(&self.path, &self.log);
        }
        (self.log)(&format!("listening {}", self.path.display()));
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = listener.try_clone().ok();
        let (host, log, ids) = (self.host.clone(), self.log.clone(), self.ids.clone());
        std::thread::Builder::new().name("accept".into()).spawn(move || {
            for conn in listener.incoming() {
                let Ok(stream) = conn else { break };
                let id = ids.fetch_add(1, Ordering::SeqCst) + 1;
                spawn_client(id, stream, host.clone(), log.clone());
            }
        })?;
        Ok(true)
    }
}

fn spawn_client(id: u32, stream: UnixStream, host: Arc<Host>, log: Log) {
    let (Ok(read_half), Ok(write_half), Ok(ctl)) = (stream.try_clone(), stream.try_clone(), stream.try_clone()) else {
        log(&format!("client {id}: ソケットを複製できない"));
        return;
    };
    let (tx, rx) = sync_channel::<Vec<u8>>(QUEUE);
    let client = Arc::new(SocketClient { id, tx, stream: ctl, log: log.clone() });
    // 書きのスレッド: Client が（host の保持も含めて）全部落ちると tx が閉じて終わる
    let wlog = log.clone();
    let wclient = Arc::downgrade(&client);
    let _ = std::thread::Builder::new().name(format!("client-{id}-w")).spawn(move || {
        let mut w = write_half;
        while let Ok(bytes) = rx.recv() {
            if let Err(e) = w.write_all(&bytes).and_then(|_| w.flush()) {
                wlog(&format!("client {id}: 書けない: {e}"));
                if let Some(c) = wclient.upgrade() {
                    let _ = c.stream_shutdown();
                }
                break;
            }
        }
    });
    let _ = std::thread::Builder::new().name(format!("client-{id}")).spawn(move || serve(client, read_half, host, log));
}

fn serve(client: Arc<SocketClient>, mut stream: UnixStream, host: Arc<Host>, log: Log) {
    let id = client.id;
    log(&format!("client {id} connected"));
    let dyn_client: Arc<dyn Client> = client.clone();
    // 読みのスレッドが落ちても disconnected は必ず呼ぶ（active の取り残しを防ぐ）
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut reader = LineReader::new();
        let mut buf = [0u8; 4096];
        let handle = |line: &str| {
            if line.is_empty() {
                return;
            }
            // 1 つの命令の失敗で DLL との接続を切らない（DLL は返事が来なければ素通しにする）
            if catch_unwind(AssertUnwindSafe(|| host.on_line(&dyn_client, line))).is_err() {
                log(&format!("client {id}: {line} -> panic（この行は捨てた）"));
            }
        };
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    for l in reader.push(&buf[..n]) {
                        handle(&l);
                    }
                }
            }
        }
        if let Some(last) = reader.finish() {
            handle(&last);
        }
    }));
    if result.is_err() {
        log(&format!("client {id}: 読みのスレッドが落ちた"));
    }
    host.disconnected(&dyn_client);
    // ここでは socket を閉じない。待ち行列に残った返事は書きのスレッドが書き切り、Client が全部落ちたら（tx が閉じて）閉じる
    // （片方向だけ閉じて返事を待つ道具の返事を落とさない）
    log(&format!("client {id} closed"));
}

/// 隔離されたアプリ（AppContainer で整合性が低い）からもつなげるようにする（Windows）。
/// ソケットへの接続には書き込みの権限が要るので、ALL APPLICATION PACKAGES（S-1-15-2-1・S-1-15-2-2）に許し、整合性を低にする。
/// **Windows の実機では未確認**（この PC は Linux）
fn allow_app_containers(path: &Path, log: &Log) {
    let icacls = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("icacls").args(args).output().ok()?;
        if out.status.success() {
            None
        } else {
            Some(String::from_utf8_lossy(&out.stdout).into_owned())
        }
    };
    let dir = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let file = path.to_string_lossy().into_owned();
    let r = icacls(&[&dir, "/grant", "*S-1-15-2-1:(RX)", "*S-1-15-2-2:(RX)"])
        .or_else(|| icacls(&[&file, "/grant", "*S-1-15-2-1:(M)", "*S-1-15-2-2:(M)", "/setintegritylevel", "L"]));
    if let Some(e) = r {
        log(&format!("ソケットの権限を変えられない: {e}"));
    }
}
