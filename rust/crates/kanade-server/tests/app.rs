//! DesktopApp の役の試験（設定の読み直し・保存・admin・入力の記録の付け外し・日付の時計）。本物の辞書が要る（KANADE_DICT_DIR）

use kanade_dict::EmojiShortcodes;
use kanade_engine::{CandidateSource, DateCandidates, DictSource, Engine, EngineSettings};
use kanade_host::Host;
use kanade_server::app::{local_now, DesktopApp};
use kanade_server::resources::Resources;
use kanade_settings::{DesktopSettings, Store};
use kanade_text::{lossy, u16s};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Env {
    dir: PathBuf,
    app: Arc<DesktopApp>,
    host: Arc<Host>,
    source: Arc<DictSource>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dict_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("KANADE_DICT_DIR").expect("KANADE_DICT_DIR が無い（scripts/rust-dict-prepare.sh で辞書を展開して指定する）"))
}

/// `prepare` で設定のフォルダに前もって書いておき、`start` するか
fn env(tag: &str, prepare: impl FnOnce(&Store), start: bool) -> Env {
    let dir = std::env::temp_dir().join(format!("kanade-app-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let store = Store::new(dir.join("cfg"));
    fs::create_dir_all(&store.dir).unwrap();
    prepare(&store);
    let source = Arc::new(Resources::new(dict_dir()).dict_source_with(DateCandidates::with_clock(local_now)).unwrap());
    let dyn_source: Arc<dyn CandidateSource> = source.clone();
    let engine = Engine::new(EngineSettings::default(), Some(dyn_source), EmojiShortcodes::default_table());
    let host = Arc::new(Host::new(engine));
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let l = log.clone();
    let app = DesktopApp::new(Store::new(store.dir.clone()), host.clone(), source.clone(), Arc::new(move |s| l.lock().unwrap().push(s.to_string())), dir.join("engine.log"), false);
    if start {
        app.start();
    }
    Env { dir, app, host, source, log }
}

fn logged(e: &Env, needle: &str) -> bool {
    e.log.lock().unwrap().iter().any(|l| l.contains(needle))
}

fn first(e: &Env, reading: &str) -> Vec<String> {
    e.source.convert(&u16s(reading), 10).iter().map(|c| lossy(&c.text())).collect()
}

#[test]
fn start_applies_settings_dictionary_snippets_and_clock() {
    let e = env("start", |s| {
        fs::write(s.settings_file(), "live_conversion=false\npunctuation=，．\nzenz_mode=RERANK\nstart_mode=ENGLISH\nlast_japanese=true\ninput_log_limited_apps=foo\n").unwrap();
        fs::write(s.user_dictionary_file(), "かなで Kanade\nてすとごい テスト語彙\n").unwrap();
        fs::write(s.snippets_file(), "@@ me@example.com\n").unwrap();
    }, true);
    let (live, punct, snippets) = e.host.locked(|st| {
        let en = st.engine();
        (en.settings().live_conversion, lossy(&en.settings().punctuation), en.snippets().len())
    });
    assert!(!live);
    assert_eq!(punct, "，．");
    assert_eq!(snippets, 1);
    assert!(e.host.is_japanese(), "前回の日本語のオンを戻す");
    assert!(first(&e, "てすとごい").contains(&"テスト語彙".to_string()));
    // 日付の候補（時計が付いている）。きょうの年が入る
    let year = jiff::Zoned::now().year().to_string();
    let dates: Vec<String> = e.source.segment_candidates(&u16s("きょう"), 20).iter().map(|c| lossy(c)).collect();
    assert!(dates.iter().any(|c| c.contains(&year)), "{dates:?}");
    assert!(logged(&e, "設定を読んだ"));
}

#[test]
fn watcher_rereads_changed_files() {
    let e = env("watch", |_| {}, true);
    assert!(e.host.locked(|st| st.engine().settings().live_conversion));
    std::thread::sleep(Duration::from_millis(1100));
    let mut s = e.app.store().load_settings().unwrap();
    s.live_conversion = false;
    e.app.store().save_settings(&s).unwrap();
    fs::write(e.app.store().user_dictionary_file(), "うぉっち 見張り\n").unwrap();
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until && e.host.locked(|st| st.engine().settings().live_conversion) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!e.host.locked(|st| st.engine().settings().live_conversion), "2 秒ごとの見張りが読み直す");
    assert!(first(&e, "うぉっち").contains(&"見張り".to_string()));
    assert!(logged(&e, "設定を読み直した"));
}

#[test]
fn broken_settings_keep_current() {
    let e = env("broken", |s| fs::write(s.settings_file(), "live_conversion=false\n").unwrap(), true);
    assert!(!e.host.locked(|st| st.engine().settings().live_conversion));
    fs::write(e.app.store().settings_file(), "live_conversion=true\nremote_apps=\\u12\n").unwrap();
    e.app.apply(false);
    assert!(!e.host.locked(|st| st.engine().settings().live_conversion), "読めなければ今のまま");
    assert!(logged(&e, "設定を読めない"));
}

#[test]
fn zenz_mode_and_toggles_reach_host() {
    let e = env("toggles", |s| fs::write(s.settings_file(), "toggle_triggers=F13\nkey_style=MAC\nzenz_mode=RERANK\n").unwrap(), true);
    assert_eq!(e.host.locked(|st| st.key_style()), kanade_host::KeyStyle::Mac);
}

#[test]
fn admin_export_import_roundtrip() {
    let e = env("admin-ei", |s| s.save_settings(&DesktopSettings { pair_brackets: false, ..DesktopSettings::default() }).unwrap(), true);
    let out = e.dir.join("out.json");
    let (ok, msg) = e.app.handle_admin("export-android", out.to_str().unwrap());
    assert!(ok, "{msg}");
    assert!(out.exists());
    // 別の設定に変えてから読み込む
    let mut s = e.app.store().load_settings().unwrap();
    s.pair_brackets = true;
    e.app.store().save_settings(&s).unwrap();
    e.app.apply(false);
    assert!(e.host.locked(|st| st.engine().settings().pair_brackets));
    let (ok, msg) = e.app.handle_admin("import-android", out.to_str().unwrap());
    assert!(ok, "{msg}");
    assert!(!e.host.locked(|st| st.engine().settings().pair_brackets), "読み込んだ設定がエンジンに入る");
    let (ok, _) = e.app.handle_admin("import-android", e.dir.join("nothing.json").to_str().unwrap());
    assert!(!ok);
    let (ok, msg) = e.app.handle_admin("bogus", "");
    assert!(!ok && msg.contains("bogus"));
}

#[test]
fn admin_clear_learning_saves_empty() {
    let e = env("admin-learn", |_| {}, true);
    e.source.learn(&u16s("ほげほげ"), &u16s("保毛保毛"));
    e.app.save();
    assert!(fs::read_to_string(e.app.store().learning_file()).unwrap().contains("保毛保毛"));
    let (ok, _) = e.app.handle_admin("clear-learning", "");
    assert!(ok);
    assert!(!fs::read_to_string(e.app.store().learning_file()).unwrap().contains("保毛保毛"));
    assert!(!e.source.is_learned(&u16s("ほげほげ"), &u16s("保毛保毛")));
}

#[test]
fn admin_clear_input_log_without_writer() {
    let e = env("admin-log", |_| {}, true);
    let d = e.app.store().input_log_dir();
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("2026-01-01.jsonl"), "{}\n").unwrap();
    fs::write(d.join("2026-01-02.jsonl"), "{}\n").unwrap();
    let (ok, msg) = e.app.handle_admin("clear-input-log", "");
    assert!(ok, "{msg}");
    assert!(msg.contains('2'), "{msg}");
    assert!(!d.join("2026-01-01.jsonl").exists());
}

#[test]
fn input_log_attaches_and_detaches_with_settings() {
    let e = env("inlog", |s| s.save_settings(&DesktopSettings { input_log: true, ..DesktopSettings::default() }).unwrap(), true);
    assert!(logged(&e, "入力の記録を始めた"));
    let mut s = e.app.store().load_settings().unwrap();
    s.input_log = false;
    e.app.store().save_settings(&s).unwrap();
    e.app.apply(false);
    assert!(logged(&e, "入力の記録をやめた"));
    s.input_log = true;
    e.app.store().save_settings(&s).unwrap();
    e.app.apply(false);
    assert_eq!(e.log.lock().unwrap().iter().filter(|l| l.contains("入力の記録を始めた")).count(), 2);
    e.app.shutdown();
}

#[test]
fn save_writes_last_japanese_once_changed() {
    let e = env("save", |_| {}, true);
    assert!(!e.app.store().read(&e.app.store().settings_file()).contains("last_japanese=true"));
    e.host.set_japanese(true);
    e.app.save();
    assert!(e.app.store().read(&e.app.store().settings_file()).contains("last_japanese=true"));
    assert!(e.app.store().load_settings().unwrap().last_japanese);
}

#[test]
fn menu_ignores_unknown_action() {
    // 知らない操作は何もしない（本物のエディタを開いてしまう操作は試験で呼ばない）
    let e = env("menu", |_| {}, true);
    e.app.handle_menu("unknown");
}

/// 音声の設定: 設定を替えて読み直すと DesktopVoice・host・効果音の旗に入る（次の回・次の仕事から効く）
#[test]
fn voice_settings_reach_voice_host_and_earcons() {
    use kanade_server::voice::{attach, DesktopVoice, FinalRecognizer, NoMic, PartialRecognizer, Slots, VoiceConfig, VoiceParts};
    use kanade_voice::catalog::{self, VoiceFinal};
    use std::sync::atomic::{AtomicBool, Ordering};

    struct NoSlots;
    impl Slots for NoSlots {
        fn get(&mut self, _: bool, _: VoiceFinal) -> Option<&mut dyn FinalRecognizer> {
            None
        }
        fn loaded(&mut self, _: bool) -> Option<(VoiceFinal, &mut dyn FinalRecognizer)> {
            None
        }
        fn unload(&mut self) {}
        fn is_loaded(&self) -> bool {
            false
        }
        fn last_model(&self) -> Option<VoiceFinal> {
            None
        }
    }
    struct NoPartial;
    impl PartialRecognizer for NoPartial {
        fn is_ready(&self) -> bool {
            false
        }
        fn recognize(&mut self, _: &[f32]) -> Option<String> {
            None
        }
    }

    let e = env("voice", |_| {}, false);
    let parts = VoiceParts {
        input: Box::new(NoMic),
        slots: Box::new(NoSlots),
        partial: Box::new(NoPartial),
        log: Arc::new(|_| {}),
        data: e.dir.clone(),
        config: VoiceConfig::default(),
        hold_wav: None,
    };
    let voice: Arc<DesktopVoice> = Arc::new(attach(&e.host, parts).unwrap());
    let flag = Arc::new(AtomicBool::new(true));
    e.app.set_voice(voice.clone());
    e.app.set_earcon_switch(flag.clone());
    e.app.start();
    // 既定
    assert!(voice.config().spoken_punctuation);
    assert_eq!(e.host.voice_settings().map(|v| (v.0, v.1)), Some((true, 60)));
    assert!(flag.load(Ordering::SeqCst));

    // 替える
    let mut s = e.app.store().load_settings().unwrap();
    s.spoken_punctuation = false;
    s.voice_sounds = false;
    s.voice_commands = false;
    s.continuous_idle_seconds = 0;
    s.voice_final = catalog::ALL.iter().find(|m| m.id != VoiceFinal::default_model().id && !m.english).map(|m| m.id.to_string()).unwrap();
    s.ui_language = "en".into();
    e.app.store().save_settings(&s).unwrap();
    e.app.apply(false);
    let c = voice.config();
    assert!(!c.spoken_punctuation);
    assert_eq!(c.final_model.id, s.voice_final);
    assert!(!flag.load(Ordering::SeqCst));
    assert_eq!(e.host.voice_settings().map(|v| (v.0, v.1)), Some((false, 0)));
    // 表示の言語は OS に従い、設定の ui_language（ここでは en）は使わない
    assert_eq!(e.host.voice_settings().map(|v| v.2), Some(kanade_settings::ui::english()));
    assert_eq!(kanade_settings::ui::english(), kanade_settings::ui::is_english_for(&kanade_settings::ui::display_language()));

    // 戻す
    let s2 = kanade_settings::DesktopSettings::default();
    e.app.store().save_settings(&s2).unwrap();
    e.app.apply(false);
    assert!(voice.config().spoken_punctuation);
    assert!(flag.load(Ordering::SeqCst));
    assert_eq!(e.host.voice_settings().map(|v| (v.0, v.1)), Some((true, 60)));
    e.app.shutdown();
    voice.close(Instant::now() + Duration::from_secs(1));
}

#[derive(Default)]
struct Dll(Mutex<Vec<String>>);

impl kanade_host::Client for Dll {
    fn id(&self) -> u32 {
        1
    }
    fn send(&self, lines: Vec<String>) {
        self.0.lock().unwrap().extend(lines);
    }
}

/// PC の field 行を通して、候補選択の学習が保存されるかを確かめる。
#[test]
fn private_fields_do_not_save_learning() {
    let e = env("private-learning", |_| {}, true);
    let dll = Arc::new(Dll::default());
    let client: Arc<dyn kanade_host::Client> = dll.clone();
    for line in ["hello\t1\t1\tfake", "focus\t1", "mode\t1"] {
        e.host.on_line(&client, line);
    }
    let mut id = 0;
    let mut choose = |kind: &str, reading: &str| {
        e.host.on_line(&client, &format!("field\t{kind}\tbrowser\t"));
        dll.0.lock().unwrap().clear();
        let keys = reading.chars().map(|c| (c.to_ascii_uppercase() as u32, c as u32));
        for (vk, ch) in keys.chain([(32, 32), (32, 32), (13, 0)]) {
            id += 1;
            e.host.on_line(&client, &format!("key\t{id}\td\t{vk}\t{ch}\t0\t0"));
            id += 1;
            e.host.on_line(&client, &format!("key\t{id}\tu\t{vk}\t0\t0\t0"));
        }
        assert!(dll.0.lock().unwrap().iter().any(|line| line.contains("\tcommit\t")), "{kind}: 確定しなかった");
        e.app.save();
        fs::read_to_string(e.app.store().learning_file()).unwrap()
    };
    let normal = choose("normal", "henkan");
    assert!(!normal.is_empty(), "通常の欄で学習されなかった");
    assert_eq!(choose("nolearn", "kanji"), normal);
    assert_eq!(choose("secret", "tenki"), normal);
    let resumed = choose("plain", "kanji");
    assert_ne!(resumed, normal, "通常の欄に戻っても学習されない");
    assert_ne!(choose("plain", "tenki"), resumed, "秘密の欄と同じ読みでも通常の欄なら学習する");
}

/// 設定の app_rules が host に届き、使ったアプリが残る。逆引きの辞書で、覚えていない漢字の文も再変換できる
#[test]
fn app_rules_recent_apps_and_reverse_dictionary() {
    let e = env(
        "front",
        |s| {
            let settings = DesktopSettings { app_rules: "app=a.exe&title=&start=JAPANESE".into(), ..Default::default() };
            s.save_settings(&settings).unwrap();
        },
        true,
    );
    let dll = Arc::new(Dll::default());
    let client: Arc<dyn kanade_host::Client> = dll.clone();
    for line in ["hello\t1\t1\tfake", "focus\t1", "field\tnormal\ta.exe\t"] {
        e.host.on_line(&client, line);
    }
    assert!(e.host.is_japanese());
    dll.0.lock().unwrap().clear();
    e.host.on_line(&client, "key\t7\td\t32\t32\t0\t0\t日本語");
    let out = dll.0.lock().unwrap().clone();
    assert!(out.iter().any(|l| l.starts_with("c\t7\tcompose\t日本語\t")), "{out:?}");
    let file = e.dir.join("cfg").join("recent-apps.txt");
    let until = Instant::now() + Duration::from_secs(3);
    while fs::read_to_string(&file).unwrap_or_default() != "a.exe\n" {
        assert!(Instant::now() < until, "recent-apps.txt が書かれない");
        std::thread::sleep(Duration::from_millis(10));
    }
}
