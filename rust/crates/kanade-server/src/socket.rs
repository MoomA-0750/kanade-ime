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
    // `exists()` で先に分けない: Windows の AF_UNIX のソケットはリパースポイントで、std の metadata が失敗しうる
    UnixStream::connect(path).is_ok()
}

/// 既定のソケットの場所。Windows は `%USERPROFILE%\.kanade\engine.sock`、macOS は `~/Library/Application Support/Kanade/engine.sock`、
/// ほかは `$XDG_RUNTIME_DIR/kanade-engine.sock`（AppData に置かない理由は Kotlin の `SocketServer.defaultPath`）。
/// `XDG_RUNTIME_DIR` が無いときは、共有の一時フォルダーに直接置かず、自分専用のフォルダー `<一時フォルダー>/kanade-<uid>/engine.sock`
/// （0700。[`SocketServer::start`] が作って確かめる）に置く
pub fn default_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    if std::env::var_os("LOCALAPPDATA").is_some() {
        return home.join(".kanade").join("engine.sock");
    }
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/Kanade/engine.sock");
    }
    runtime_socket_path(std::env::var_os("XDG_RUNTIME_DIR").as_deref())
}

/// Linux などの置き場: `XDG_RUNTIME_DIR` があればその下、無ければ（空も）自分専用のフォルダーの下
pub fn runtime_socket_path(xdg_runtime_dir: Option<&std::ffi::OsStr>) -> PathBuf {
    match xdg_runtime_dir.filter(|d| !d.is_empty()) {
        Some(run) => PathBuf::from(run).join("kanade-engine.sock"),
        None => fallback_dir().join("engine.sock"),
    }
}

/// 設定の画面からの頼みごと（admin）だけを受ける口（Windows）。ふだんの口は隔離されたアプリ（AppContainer）にも開くので、
/// admin はそこで受けず、権限を足さないこの口で受ける（docs/decisions.md 2026-11-30「ソケットの相手の範囲」）。ほかの OS は None（ふだんの口で受ける）
pub fn admin_path_for(socket: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        Some(socket.with_file_name("admin.sock"))
    } else {
        None
    }
}

#[cfg(unix)]
fn fallback_dir() -> PathBuf {
    // SAFETY: geteuid は引数を取らず、失敗しない
    let uid = unsafe { libc::geteuid() };
    std::env::temp_dir().join(format!("kanade-{uid}"))
}

#[cfg(not(unix))]
fn fallback_dir() -> PathBuf {
    std::env::temp_dir().join("kanade")
}

/// ソケットを置くフォルダーを確かめる（unix）。無ければ 0700 で作る。シンボリックリンク・フォルダーでない・
/// 自分の持ち物でない・ほかの人（グループ・その他）が書けるフォルダーなら失敗にする（共有の /tmp に置かない・すり替えられない）
#[cfg(unix)]
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    if let Err(e) = std::fs::symlink_metadata(dir) {
        if e.kind() != ErrorKind::NotFound {
            return Err(e);
        }
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    let m = std::fs::symlink_metadata(dir)?;
    let bad = |why: &str| Err(Error::new(ErrorKind::PermissionDenied, format!("ソケットを置けない（{why}）: {}", dir.display())));
    if !m.is_dir() {
        return bad("フォルダーでない・シンボリックリンク");
    }
    // SAFETY: geteuid は引数を取らず、失敗しない
    if m.uid() != unsafe { libc::geteuid() } {
        return bad("自分の持ち物でない");
    }
    if m.mode() & 0o022 != 0 {
        return bad("ほかの人が書ける");
    }
    Ok(())
}

struct SocketClient {
    id: u32,
    /// 設定の画面からの頼みごと（admin）を受けてよい口からのつなぎか
    admin: bool,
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
    fn may_admin(&self) -> bool {
        self.admin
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
    /// admin だけを受ける口（[`admin_path_for`]）。あれば、ふだんの口からの admin は断る
    admin_path: Option<PathBuf>,
    host: Arc<Host>,
    log: Log,
    ids: Arc<AtomicU32>,
    /// 試験が止めるための、待ち受けの口の控え
    listener: Mutex<Option<UnixListener>>,
}

impl SocketServer {
    pub fn new(path: PathBuf, host: Arc<Host>, log: Log) -> Self {
        SocketServer { path, admin_path: None, host, log, ids: Arc::new(AtomicU32::new(0)), listener: Mutex::new(None) }
    }

    /// admin を別の口で受ける（Windows の本番は [`admin_path_for`] の場所）
    pub fn with_admin_socket(mut self, path: PathBuf) -> Self {
        self.admin_path = Some(path);
        self
    }

    /// 待ち受けを始める（受けのスレッドを起こして返る）。別のエンジンがもう動いていれば `Ok(false)`。
    /// 置き場のフォルダーが自分専用でなければ（unix）失敗する
    pub fn start(&self) -> std::io::Result<bool> {
        let Some(listener) = self.bind(&self.path, true)? else { return Ok(false) };
        let admin = match &self.admin_path {
            Some(p) => match self.bind(p, false)? {
                Some(l) => Some(l),
                None => return Ok(false),
            },
            None => None,
        };
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = listener.try_clone().ok();
        self.accept(listener, self.admin_path.is_none(), "accept")?;
        if let Some(l) = admin {
            self.accept(l, true, "accept-admin")?;
        }
        Ok(true)
    }

    /// 口を開く。`app_containers` なら隔離されたアプリからもつなげるようにする（Windows）
    fn bind(&self, path: &Path, app_containers: bool) -> std::io::Result<Option<UnixListener>> {
        if let Some(dir) = path.parent() {
            #[cfg(unix)]
            ensure_private_dir(dir)?;
            #[cfg(not(unix))]
            std::fs::create_dir_all(dir)?;
        }
        // 同時に起きた 2 つが、相手の生きたソケットを消して置き換えないよう、確かめ・削除・bind を錠の中で行う。
        // 錠を作れない場所では錠なしで続ける
        let mut lock_name = path.as_os_str().to_owned();
        lock_name.push(".lock");
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_name).ok();
        if let Some(Err(e)) = lock.as_ref().map(std::fs::File::lock) {
            (self.log)(&format!("ソケットの錠を取れない: {e}"));
        }
        if is_alive(path) {
            return Ok(None);
        }
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        if cfg!(windows) && app_containers {
            allow_app_containers(path, &self.log);
        }
        (self.log)(&format!("listening {}", path.display()));
        Ok(Some(listener))
    }

    fn accept(&self, listener: UnixListener, admin: bool, name: &str) -> std::io::Result<()> {
        let (host, log, ids) = (self.host.clone(), self.log.clone(), self.ids.clone());
        std::thread::Builder::new().name(name.into()).spawn(move || {
            for conn in listener.incoming() {
                let stream = match conn {
                    Ok(s) => s,
                    Err(e) => {
                        // EMFILE などの一時的な誤りで受け付けを止めない（止めると口は開いたまま返事が来なくなる）
                        log(&format!("accept に失敗: {e}"));
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        continue;
                    }
                };
                let id = ids.fetch_add(1, Ordering::SeqCst) + 1;
                spawn_client(id, admin, stream, host.clone(), log.clone());
            }
        })?;
        Ok(())
    }
}

fn spawn_client(id: u32, admin: bool, stream: UnixStream, host: Arc<Host>, log: Log) {
    let (Ok(read_half), Ok(write_half), Ok(ctl)) = (stream.try_clone(), stream.try_clone(), stream.try_clone()) else {
        log(&format!("client {id}: ソケットを複製できない"));
        return;
    };
    let (tx, rx) = sync_channel::<Vec<u8>>(QUEUE);
    let client = Arc::new(SocketClient { id, admin, tx, stream: ctl, log: log.clone() });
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
                // 行はキー・文字を含みうるので、種類名と長さだけ書く
                log(&format!("client {id}: {} -> panic（この行は捨てた）", kanade_host::protocol::redact(line)));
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
