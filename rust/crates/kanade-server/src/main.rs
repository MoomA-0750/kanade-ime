//! kanade-engine（Rust 版。Kotlin の desktop の Main）
//!
//! ```text
//! kanade-engine serve [--data DIR] [--socket PATH] [--config DIR]   DLL を待つ（常駐するエンジン）
//! kanade-engine send [--socket PATH] <行>...          動いているエンジンへ、タブ区切りの行をそのまま送り、1 秒のあいだに届いた行を出す
//! kanade-engine zenz [--data DIR] <読み>...           zenz を読み、辞書の候補を並べ替えた結果を出す（ネイティブの確認）
//! kanade-engine voice [--data DIR] [--english] [--model ID] <wav>...   wav（16kHz モノラル 16bit）を確定の文のモデルで文字にする
//! kanade-engine voice [--data DIR] --reazon <wav>...  途中の文字のモデル（ReazonSpeech）で文字にする
//! kanade-engine voice [--data DIR] [--model ID] --listen <wav> [待ちms] [--fast]   聞き続けるモードに wav をマイクの代わりに流し、入った文を出す
//! kanade-engine import-android [--config DIR] <json>   Android 版の設定の書き出しを読み込む（エンジンが動いていないとき、設定の画面が呼ぶ）
//! ```
//! `type`（キー列を同じプロセスで流す）は未実装（Kotlin の `KeyScript` の写しが要る）。設定・学習・入力の記録は `app`（DesktopApp の役）

// Windows: 常駐のエンジンはタスクから起こすので、コンソールの窓を出さない（Kotlin の javaw）。CLI は main の頭で呼んだ側の画面につなぐ
#![cfg_attr(windows, windows_subsystem = "windows")]

use kanade_dict::EmojiShortcodes;
use kanade_engine::{CandidateSource, DateCandidates, DictSource, Engine, EngineSettings};
use kanade_host::jobs::{default_threads, ModelBox, WorkerConfig};
use kanade_host::protocol::{self, LineReader};
use kanade_host::Host;
use kanade_lm::{Reranker, ZenzModel};
use kanade_server::app::{local_now, DesktopApp};
use kanade_server::modelguard::{ModelGuard, ModelJob};
use kanade_server::resources::{default_data_dir, zenz_library, Resources};
use kanade_server::socket::{admin_path_for, default_path, is_alive, SocketServer, UnixStream};
use kanade_settings::Store;
use kanade_text::u16s;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 呼んだ側のコンソールがあればつなぐ（出力先を指定して起こされたときは、そのまま）
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE};
    // SAFETY: 引数の要らない Win32 の呼び出し。失敗しても何も起きない
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn usage() -> ExitCode {
    println!(
        "kanade-engine serve [--data DIR] [--socket PATH] [--config DIR]   DLL を待つ（常駐するエンジン）\n\
         kanade-engine send [--socket PATH] <行>...          タブ区切りの行をそのまま送り、1 秒のあいだに届いた行を出す\n\
         kanade-engine zenz [--data DIR] <読み>...           zenz を読み、辞書の候補を並べ替えた結果を出す\n\
         kanade-engine voice [--data DIR] [--english] [--model ID] <wav>...   wav（16kHz モノラル）を文字にする\n\
         kanade-engine voice [--data DIR] --reazon <wav>...  途中の文字のモデル（ReazonSpeech）で文字にする\n\
         kanade-engine voice [--data DIR] [--model ID] --listen <wav> [待ちms] [--fast]   聞き続けるモードに wav を流し、区切りごとに入った文を出す（--fast は実時間を待たない）\n\
         kanade-engine import-android [--config DIR] <json>   Android 版の設定の書き出しを読み込む"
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
    #[cfg(windows)]
    attach_console();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let data = take_option(&mut args, "--data").map_or_else(default_data_dir, PathBuf::from);
    let socket = take_option(&mut args, "--socket").map_or_else(default_path, PathBuf::from);
    let store_dir = take_option(&mut args, "--config").map_or_else(kanade_settings::default_dir, PathBuf::from);
    match args.first().map(String::as_str) {
        Some("serve") => serve(data, socket, store_dir),
        Some("send") => send(socket, &args[1..]),
        Some("zenz") => zenz(data, &args[1..]),
        Some("voice") => voice(data, args[1..].to_vec()),
        Some("import-android") => import_android(store_dir, args.get(1)),
        // serve が壊れたモデルを自分の中で開く前に、子として起こす（modelguard.rs）
        Some("probe") => match kanade_server::modelguard::run_probe(&args[1..]) {
            Ok(()) => {
                println!("probe ok");
                ExitCode::SUCCESS
            }
            Err(e) => {
                println!("probe ng: {e}");
                ExitCode::from(3)
            }
        },
        Some(_) => usage(),
        None => {
            let _ = usage();
            ExitCode::SUCCESS
        }
    }
}

fn serve(data: PathBuf, socket: PathBuf, store_dir: PathBuf) -> ExitCode {
    let log = file_log();
    if is_alive(&socket) {
        log(&format!("別のエンジンが動いている: {}", socket.display()));
        return ExitCode::from(1);
    }
    let started = Instant::now();
    let res = Resources::new(data);
    // 日付の候補は引くたびに今の時刻を見る（常駐しても日をまたいで合う）
    // 辞書が無い・壊れているときも止まらず、かなだけで動く（記録に理由を書く）
    let source: Arc<DictSource> = match res.dict_source_with(DateCandidates::with_clock(local_now)) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            log(&format!("辞書を読めない（辞書なしで動く）: {e}"));
            Arc::new(res.empty_dict_source(DateCandidates::with_clock(local_now)))
        }
    };
    log(&format!("辞書を読んだ {}ms", started.elapsed().as_millis()));
    // 設定は DesktopApp が読んで入れる（最初は既定の設定で作る）
    let dyn_source: Arc<dyn CandidateSource> = source.clone();
    let engine = Engine::new(EngineSettings::default(), Some(dyn_source.clone()), EmojiShortcodes::default_table());
    let host = Arc::new(Host::new(engine));
    // ネイティブのモデルは、開く前に形を確かめ、子（自分を `probe` で起こす）で試し読みする（壊れたモデルで落ちない。modelguard.rs）
    let guard = Arc::new(ModelGuard::new(std::env::current_exe().ok(), &res.cache, log.clone()));
    let zenz = start_zenz(&host, &res, dyn_source, &log, guard.clone());
    // 音声入力（Kotlin は必ず付ける。確定の文のモデルは後から落として選べるので、いま入っていなくても付ける）
    let voice = {
        use kanade_server::resources::{sherpa_library, whisper_library};
        use kanade_server::voice::{attach, desktop_parts, ModelPlaces};
        let places = ModelPlaces { data: res.data.clone(), whisper_library: whisper_library(), sherpa_library: sherpa_library(), guard: Some(guard.clone()) };
        host.set_diag_log(Some(log.clone()));
        #[cfg(feature = "audio")]
        let input = kanade_server::audio::default_input(log.clone());
        #[cfg(not(feature = "audio"))]
        let input = None;
        match attach(&host, desktop_parts(places, log.clone(), input)) {
            Ok(v) => Some(Arc::new(v)),
            Err(e) => {
                log(&format!("音声のスレッドを起こせない: {e}"));
                None
            }
        }
    };
    let app = DesktopApp::new(Store::new(store_dir), host.clone(), source, log.clone(), log_file(), zenz);
    #[cfg(feature = "audio")]
    match kanade_server::audio::earcon_sink(log.clone()) {
        Ok((sink, flag)) => {
            host.set_earcon_sink(Some(sink));
            app.set_earcon_switch(flag);
        }
        Err(e) => log(&format!("効果音のスレッドを起こせない: {e}")),
    }
    if let Some(v) = &voice {
        app.set_voice(v.clone());
    }
    app.start();
    let mut server = SocketServer::new(socket.clone(), host.clone(), log.clone());
    if let Some(admin) = admin_path_for(&socket) {
        server = server.with_admin_socket(admin);
    }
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
    // SIGINT・SIGTERM（Windows は Ctrl+C）で、学習・入力の記録を保存して終わる（Kotlin の shutdown hook）
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let _keep_tx = tx.clone(); // 登録に失敗しても受け口が閉じて即終わりにならないように
    if let Err(e) = ctrlc::set_handler(move || {
        let _ = tx.send(());
    }) {
        log(&format!("終了の知らせを受けられない: {e}"));
    }
    let _ = rx.recv();
    log("終わる");
    // 締め切りは host の作業のスレッドと音声を合わせて 1 秒（V9）。音声は Host::close の後に閉じる
    let deadline = Instant::now() + Duration::from_secs(1);
    let zenz_done = app.shutdown();
    let voice_done = voice.is_none_or(|v| v.close(deadline));
    if !zenz_done || !voice_done {
        // 推論・認識の途中（FFI の中）のスレッドを残したまま普通に終えると落ちうるので、記録を書いた後すぐ終える
        log("作業のスレッドを待たずに終える");
        exit_now();
    }
    ExitCode::SUCCESS
}

/// 後始末（static のデストラクタ）をせずにプロセスを終える
fn exit_now() -> ! {
    #[cfg(unix)]
    // SAFETY: 後始末をせずにプロセスを終えるだけ（記録は書き終えている）
    unsafe {
        libc::_exit(0)
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        // SAFETY: 自分のプロセスを終えるだけ
        unsafe { TerminateProcess(GetCurrentProcess(), 0) };
        std::process::abort()
    }
}

/// 作業のスレッドを起こせたか
fn start_zenz(host: &Arc<Host>, res: &Resources, source: Arc<dyn CandidateSource>, log: &Log, guard: Arc<ModelGuard>) -> bool {
    let lib = zenz_library();
    let Some(model) = res.zenz_model().filter(|_| lib.exists()) else {
        log(&format!("zenz なし（{}、モデル {:?}）", lib.display(), res.zenz_model()));
        return false;
    };
    let threads = default_threads();
    // 作業のスレッドの最初の仕事のときに、確かめてから開く（通らなければ zenz なしで動く）
    let open = Box::new(move || {
        guard.check(&ModelJob::Zenz { library: lib.clone(), model: model.clone() })?;
        ZenzModel::open(&lib, &model, threads).map(|m| Box::new(m) as ModelBox)
    });
    let wlog = log.clone();
    let cfg = WorkerConfig { correct: true, source: Some(source), reranker: Reranker::default(), log: wlog };
    match host.start_worker(open, cfg) {
        Ok(_) => {
            log(&format!("zenz の作業のスレッドを起こした（スレッド数 {threads}）"));
            true
        }
        Err(e) => {
            log(&format!("作業のスレッドを起こせない: {e}"));
            false
        }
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

/// 設定の画面が、エンジンが動いていないときに呼ぶ（Kotlin の `import-android`）。結果の文を出し、終了コードで成否を返す
fn import_android(store_dir: PathBuf, json: Option<&String>) -> ExitCode {
    use kanade_strings::t;
    let Some(json) = json else { return usage() };
    match Store::new(store_dir).import_android(std::path::Path::new(json)) {
        Ok(r) => {
            let settings = t("admin.import_settings", &[("count", &r.settings)]);
            let files = t("admin.import_files", &[("count", &r.files)]);
            println!("{}", t("admin.import_done", &[("settings", &settings), ("files", &files)]));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

/// 16kHz・モノラル・16bit の wav の音（44 バイトの見出しの後。Kotlin の `transcribeWav` と同じ読み方）
fn read_wav(path: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(b.get(44..).unwrap_or(&[]).as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
}

/// 音声認識の確かめ（Kotlin の `voiceCheck`）。`--listen`・`--mic` は DesktopVoice（手順 4 の後半）
fn voice(data: PathBuf, mut args: Vec<String>) -> ExitCode {
    use kanade_server::resources::{sherpa_library, whisper_library};
    use kanade_server::voice::{ModelPlaces, Models};
    use kanade_voice::catalog::VoiceFinal;
    let english = args.iter().any(|a| a == "--english");
    args.retain(|a| a != "--english");
    let chosen = take_option(&mut args, "--model");
    let log = stderr_log();
    if args.first().map(String::as_str) == Some("--reazon") {
        let rec = kanade_asr::Sherpa::open(sherpa_library())
            .map_err(|e| e.to_string())
            .and_then(|s| s.recognizer(kanade_asr::ModelKind::Transducer, &data.join("reazonspeech"), 4).map_err(|e| e.to_string()));
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                eprintln!("ReazonSpeech を読めない: {e}");
                return ExitCode::from(1);
            }
        };
        for wav in &args[1..] {
            let pcm = match read_wav(wav) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(1);
                }
            };
            let started = Instant::now();
            let text = rec.recognize(&pcm);
            println!("{wav}: {} ({}ms)", text.as_deref().unwrap_or("null"), started.elapsed().as_millis());
        }
        return ExitCode::SUCCESS;
    }
    let model_id = chosen.clone();
    if args.first().map(String::as_str) == Some("--listen") {
        return listen(data, &args[1..], english, model_id);
    }
    if args.is_empty() || args[0].starts_with("--") {
        return usage();
    }
    let model = if english { VoiceFinal::english_of(chosen.as_deref()) } else { VoiceFinal::of(chosen.as_deref()) };
    let mut models = Models::new(ModelPlaces { data, whisper_library: whisper_library(), sherpa_library: sherpa_library(), guard: None }, log);
    for wav in &args {
        let pcm = match read_wav(wav) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(1);
            }
        };
        let text = models.get(english, model).and_then(|r| r.transcribe(&pcm));
        println!("{wav}: {}", text.as_deref().unwrap_or("null"));
    }
    ExitCode::SUCCESS
}

/// 同じプロセスの中の偽の DLL（Kotlin の `FakeDll.inProcess`。音声で入った文と、声のコマンド・様子の行だけを見る）
struct ListenClient {
    document: Mutex<String>,
    received: Mutex<Vec<Vec<String>>>,
    state: Mutex<String>,
}

impl kanade_host::Client for ListenClient {
    fn id(&self) -> u32 {
        1
    }
    fn send(&self, lines: Vec<String>) {
        for l in lines {
            let f = protocol::decode(&l);
            if f.first().map(String::as_str) != Some("c") || f.len() < 3 {
                continue;
            }
            let c = f[2..].to_vec();
            let arg = |i: usize| c.get(i).cloned().unwrap_or_default();
            let mut doc = self.document.lock().unwrap_or_else(|e| e.into_inner());
            match c[0].as_str() {
                "commit" => doc.push_str(&arg(1)),
                "voiceaction" => match arg(1).as_str() {
                    "send" => doc.push('\n'),
                    "clear" => doc.clear(),
                    "undo" => {
                        let t = arg(2);
                        if doc.ends_with(&t) {
                            let n = doc.len() - t.len();
                            doc.truncate(n);
                        }
                    }
                    _ => {}
                },
                "voicestate" => *self.state.lock().unwrap_or_else(|e| e.into_inner()) = arg(1),
                _ => {}
            }
            drop(doc);
            self.received.lock().unwrap_or_else(|e| e.into_inner()).push(c);
        }
    }
}

/// 聞き続けるモードを、声を出さずに通しで確かめる（Kotlin の `voice --listen`）。`--fast` なら wav を待たずに流す
/// （区切りは音の長さで数えるので、入る文は同じになる見込み。途中の文字は時刻に左右される）
fn listen(data: PathBuf, args: &[String], english: bool, model: Option<String>) -> ExitCode {
    use kanade_server::resources::{sherpa_library, whisper_library};
    use kanade_server::voice::{attach, desktop_parts, ModelPlaces, WavInput};
    use kanade_voice::catalog::VoiceFinal;
    let fast = args.iter().any(|a| a == "--fast");
    let rest: Vec<&String> = args.iter().filter(|a| *a != "--fast").collect();
    let Some(wav) = rest.first().map(PathBuf::from) else {
        println!("wav を渡してください");
        return ExitCode::from(2);
    };
    let wait = Duration::from_millis(rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(10_000));
    let wav_ms = std::fs::metadata(&wav).map_or(0, |m| m.len().saturating_sub(44) * 1000 / 32_000);
    let log = stderr_log();
    let engine = Engine::new(EngineSettings::default(), None, EmojiShortcodes::default_table());
    let host = Arc::new(Host::new(engine));
    host.set_diag_log(Some(log.clone()));
    let input = WavInput::new(wav.clone(), fast);
    let drained = input.drained.clone();
    let places = ModelPlaces { data, whisper_library: whisper_library(), sherpa_library: sherpa_library(), guard: None };
    let mut parts = desktop_parts(places, log.clone(), Some(Box::new(input)));
    if let Some(id) = model.as_deref() {
        parts.config.final_model = VoiceFinal::of(Some(id));
        parts.config.final_model_en = VoiceFinal::english_of(Some(id));
    }
    let voice = match attach(&host, parts) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("音声のスレッドを起こせない: {e}");
            return ExitCode::from(1);
        }
    };
    let client = Arc::new(ListenClient { document: Mutex::new(String::new()), received: Mutex::new(Vec::new()), state: Mutex::new("off".into()) });
    let dyn_client: Arc<dyn kanade_host::Client> = client.clone();
    let lang = if english { "en" } else { "ja" };
    host.on_line(&dyn_client, &protocol::encode(&["hello", "1", &std::process::id().to_string(), "fcitx5"]));
    host.on_line(&dyn_client, &protocol::encode(&["voice", "toggle", lang]));
    let state = || client.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if fast {
        // 流し終えて（wav と後ろの無音 2 秒）、届け終えるまで
        let until = Instant::now() + Duration::from_millis(wav_ms * 4 + 60_000);
        while Instant::now() < until && !(drained.load(std::sync::atomic::Ordering::SeqCst) && voice.backlog() < kanade_server::voice::CHUNK) {
            std::thread::sleep(Duration::from_millis(20));
        }
    } else {
        std::thread::sleep(Duration::from_millis(wav_ms + 2000));
    }
    // 「止めて」・時間切れで終わっていなければ、もう一度押して終える
    if state() == "listen" {
        host.on_line(&dyn_client, &protocol::encode(&["voice", "toggle", lang]));
    }
    // 最後の区切りの認識を待つ（--fast は答えがそろったら早く抜ける）
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if fast && voice.pending() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    host.close();
    voice.close(Instant::now() + Duration::from_secs(1));
    println!("入った文: {}", client.document.lock().unwrap_or_else(|e| e.into_inner()));
    for c in client.received.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        if c[0] == "voiceaction" || c[0] == "voicestate" {
            println!("{}", c.join(" "));
        }
    }
    ExitCode::SUCCESS
}
