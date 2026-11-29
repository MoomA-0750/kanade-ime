//! kanade-engine（Rust 版。Kotlin の desktop の Main）
//!
//! ```text
//! kanade-engine serve [--data DIR] [--socket PATH]   DLL を待つ（常駐するエンジン）
//! kanade-engine send [--socket PATH] <行>...          動いているエンジンへ、タブ区切りの行をそのまま送り、1 秒のあいだに届いた行を出す
//! kanade-engine zenz [--data DIR] <読み>...           zenz を読み、辞書の候補を並べ替えた結果を出す（ネイティブの確認）
//! ```
//! `type`（キー列を同じプロセスで流す）は未実装（Kotlin の `KeyScript` の写しが要る）。設定（DesktopApp）は手順 5。今は既定の設定

use kanade_dict::EmojiShortcodes;
use kanade_engine::{CandidateSource, Engine, EngineSettings};
use kanade_host::jobs::{default_threads, ModelBox, WorkerConfig};
use kanade_host::protocol::{self, LineReader};
use kanade_host::Host;
use kanade_lm::{Reranker, ZenzModel};
use kanade_server::resources::{default_data_dir, zenz_library, Resources};
use kanade_server::socket::{default_path, is_alive, SocketServer, UnixStream};
use kanade_text::u16s;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn usage() -> ExitCode {
    println!(
        "kanade-engine serve [--data DIR] [--socket PATH]   DLL を待つ（常駐するエンジン）\n\
         kanade-engine send [--socket PATH] <行>...          タブ区切りの行をそのまま送り、1 秒のあいだに届いた行を出す\n\
         kanade-engine zenz [--data DIR] <読み>...           zenz を読み、辞書の候補を並べ替えた結果を出す"
    );
    ExitCode::from(2)
}

/// エンジンの記録: Windows は `%LOCALAPPDATA%\Kanade\engine.log`、macOS は `~/Library/Logs/Kanade/engine.log`、
/// Linux は `$XDG_STATE_HOME/kanade/engine.log`（ふつうは `~/.local/state/kanade`）
fn log_file() -> PathBuf {
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(l).join("Kanade").join("engine.log");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        return home.join("Library/Logs/Kanade/engine.log");
    }
    std::env::var_os("XDG_STATE_HOME").filter(|s| !s.is_empty()).map_or_else(|| home.join(".local/state"), PathBuf::from).join("kanade/engine.log")
}

type Log = Arc<dyn Fn(&str) + Send + Sync>;

fn stderr_log() -> Log {
    Arc::new(|s| eprintln!("[kanade] {s}"))
}

/// DLL・fcitx5 のアドオンが起動する（コンソールがない）ので、記録は自分でファイルに書く。1MB を超えたら前のものは捨てる
fn file_log() -> Log {
    let path = log_file();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
    let append = std::fs::metadata(&path).map_or(true, |m| m.len() < 1_000_000);
    let f = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&path);
    let Ok(f) = f else { return stderr_log() };
    let f = Mutex::new(f);
    Arc::new(move |s| {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f.lock().unwrap_or_else(|e| e.into_inner()), "[kanade] {secs} {s}");
    })
}

fn take_option(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    if i + 1 >= args.len() {
        return None;
    }
    let v = args.remove(i + 1);
    args.remove(i);
    Some(v)
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let data = take_option(&mut args, "--data").map_or_else(default_data_dir, PathBuf::from);
    let socket = take_option(&mut args, "--socket").map_or_else(default_path, PathBuf::from);
    match args.first().map(String::as_str) {
        Some("serve") => serve(data, socket),
        Some("send") => send(socket, &args[1..]),
        Some("zenz") => zenz(data, &args[1..]),
        Some(_) => usage(),
        None => {
            usage();
            ExitCode::SUCCESS
        }
    }
}

fn serve(data: PathBuf, socket: PathBuf) -> ExitCode {
    let log = file_log();
    if is_alive(&socket) {
        log(&format!("別のエンジンが動いている: {}", socket.display()));
        return ExitCode::from(1);
    }
    let started = Instant::now();
    let res = Resources::new(data);
    let source: Arc<dyn CandidateSource> = match res.dict_source(None) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            log(&format!("辞書を読めない: {e}"));
            return ExitCode::from(1);
        }
    };
    log(&format!("辞書を読んだ {}ms", started.elapsed().as_millis()));
    // 設定（DesktopApp）は手順 5。今は既定の設定
    let engine = Engine::new(EngineSettings::default(), Some(source.clone()), EmojiShortcodes::default_table());
    let host = Arc::new(Host::new(engine));
    start_zenz(&host, &res, source, &log);
    let server = SocketServer::new(socket.clone(), host.clone(), log.clone());
    match server.start() {
        Ok(true) => {}
        Ok(false) => {
            log(&format!("別のエンジンが動いている: {}", socket.display()));
            return ExitCode::from(1);
        }
        Err(e) => {
            log(&format!("待ち受けられない: {e}"));
            return ExitCode::from(1);
        }
    }
    loop {
        std::thread::park();
    }
}

fn start_zenz(host: &Arc<Host>, res: &Resources, source: Arc<dyn CandidateSource>, log: &Log) {
    let lib = zenz_library();
    let Some(model) = res.zenz_model().filter(|_| lib.exists()) else {
        log(&format!("zenz なし（{}、モデル {:?}）", lib.display(), res.zenz_model()));
        return;
    };
    let threads = default_threads();
    let open = Box::new(move || ZenzModel::open(&lib, &model, threads).map(|m| Box::new(m) as ModelBox));
    let wlog = log.clone();
    let cfg = WorkerConfig { correct: true, source: Some(source), reranker: Reranker::default(), log: wlog };
    match host.start_worker(open, cfg) {
        Ok(_) => log(&format!("zenz の作業のスレッドを起こした（スレッド数 {threads}）")),
        Err(e) => log(&format!("作業のスレッドを起こせない: {e}")),
    }
}

fn send(socket: PathBuf, lines: &[String]) -> ExitCode {
    let mut s = match UnixStream::connect(&socket) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{} につなげない: {e}", socket.display());
            return ExitCode::from(1);
        }
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(100)));
    for l in lines {
        if writeln!(s, "{l}").is_err() {
            break;
        }
    }
    let mut reader = LineReader::new();
    let mut buf = [0u8; 4096];
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => reader.push(&buf[..n]).iter().for_each(|l| println!("{}", protocol::decode(l).join("\t"))),
            Err(_) => {}
        }
    }
    let _ = s.write_all(b"bye\n");
    ExitCode::SUCCESS
}

fn zenz(data: PathBuf, readings: &[String]) -> ExitCode {
    let res = Resources::new(data);
    let source = match res.dict_source(None) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("辞書を読めない: {e}");
            return ExitCode::from(1);
        }
    };
    let (lib, Some(model)) = (zenz_library(), res.zenz_model()) else {
        eprintln!("zenz.gguf がない");
        return ExitCode::from(1);
    };
    let mut m = match ZenzModel::open(&lib, &model, default_threads()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("zenz を開けない: {e}");
            return ExitCode::from(1);
        }
    };
    for r in readings {
        let reading = u16s(r);
        let cands: Vec<_> = source.convert(&reading, 5).into_iter().map(|c| c.text()).collect();
        let t = Instant::now();
        let ranked = Reranker::default().rerank(&mut m, &[], &reading, &cands, false, &[]);
        let show = |v: &[kanade_text::U16String]| v.iter().map(|c| String::from_utf16_lossy(c)).collect::<Vec<_>>();
        match ranked {
            Ok(res) => println!("{}: 辞書 {:?} -> zenz {:?} ({}ms)", String::from_utf16_lossy(&reading), show(&cands), show(&res.candidates), t.elapsed().as_millis()),
            Err(e) => println!("{}: 失敗 {e:?}", String::from_utf16_lossy(&reading)),
        }
    }
    ExitCode::SUCCESS
}
