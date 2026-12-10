//! デスクトップのアプリの役（Kotlin の `DesktopApp`）: 設定・ユーザー辞書・スニペット・学習をエンジンに入れ、変わったら読み直し、
//! 学習を保存する。入力の記録の付け外し。設定の画面（menu）・admin の頼みごとを受ける。日付の候補に今の時刻を渡す時計も作る

use kanade_engine::{DateTime, DictSource, LogValue, InputEvent};
use kanade_host::Host;
use kanade_log::InputLogWriter;
use kanade_settings::store::write_atomic;
use kanade_settings::{ui, DesktopSettings, Store};
use kanade_voice::catalog::VoiceFinal;
use std::path::{Path, PathBuf};
use crate::voice::DesktopVoice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 今の地方時（日付の候補に使う。引くたびに時計を見る）
pub fn local_now() -> Option<DateTime> {
    let z = jiff::Zoned::now();
    Some(DateTime { year: z.year() as i32, month: z.month() as u32, day: z.day() as u32, hour: z.hour() as u32, minute: z.minute() as u32 })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct DesktopApp {
    store: Store,
    host: Arc<Host>,
    source: Arc<DictSource>,
    log: Log,
    /// エンジンの記録（engine.log）のファイル（メニューの「記録」で開く）
    log_file: PathBuf,
    /// zenz の作業のスレッドを起こしたか（入力の記録の頭の `start` に書く）
    zenz: bool,
    known: Mutex<Vec<i64>>,
    settings: Arc<Mutex<DesktopSettings>>,
    /// 入力の記録の書き手（設定の input_log がオンのあいだだけ）。付け外しと保存を 1 つずつ行う錠を兼ねる
    log_writer: Mutex<Option<Arc<InputLogWriter>>>,
    /// `save` と `apply` を 1 つずつ行う錠（見張り・admin・終わりが同時に書いて古い内容が勝たないように）
    save_lock: Mutex<()>,
    /// recent-apps.txt を 1 つずつ書き足す錠
    recent_lock: Mutex<()>,
    /// 設定の画面を開く実行ファイル（`KANADE_SETTINGS`）。無ければファイルをエディタで開く
    settings_exe: Option<PathBuf>,
    /// 音声（付けていなければ設定の音声の欄は host の分だけ入れる）
    voice: Mutex<Option<Arc<DesktopVoice>>>,
    /// 効果音の入り切りの旗（設定の voice_sounds。録音と効果音を付けた版だけ）
    earcons: Mutex<Option<Arc<AtomicBool>>>,
}

impl DesktopApp {
    pub fn new(store: Store, host: Arc<Host>, source: Arc<DictSource>, log: Log, log_file: PathBuf, zenz: bool) -> Arc<Self> {
        Arc::new(DesktopApp {
            store,
            host,
            source,
            log,
            log_file,
            zenz,
            known: Mutex::new(Vec::new()),
            settings: Arc::new(Mutex::new(DesktopSettings::default())),
            log_writer: Mutex::new(None),
            save_lock: Mutex::new(()),
            recent_lock: Mutex::new(()),
            settings_exe: std::env::var_os("KANADE_SETTINGS").map(PathBuf::from),
            voice: Mutex::new(None),
            earcons: Mutex::new(None),
        })
    }

    /// 音声の取っ手を渡す（`start` の前。設定の音声の欄を DesktopVoice に入れる）
    pub fn set_voice(&self, voice: Arc<DesktopVoice>) {
        *lock(&self.voice) = Some(voice);
    }

    /// 効果音の入り切りの旗を渡す（`start` の前）
    pub fn set_earcon_switch(&self, flag: Arc<AtomicBool>) {
        *lock(&self.earcons) = Some(flag);
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn settings(&self) -> DesktopSettings {
        lock(&self.settings).clone()
    }

    /// 最初の読み込み・host への口の取り付け・2 秒ごとの見張りのスレッドを始める
    pub fn start(self: &Arc<Self>) {
        if let Err(e) = self.store.ensure_files() {
            (self.log)(&format!("設定の置き場を作れない: {e}"));
        }
        let weak = Arc::downgrade(self);
        self.host.set_on_admin({
            let w: Weak<DesktopApp> = weak.clone();
            move |c, a| match w.upgrade() {
                Some(app) => app.handle_admin(c, a),
                None => (false, "終わりかけです".to_string()),
            }
        });
        self.host.set_on_menu({
            let w = weak.clone();
            move |a| {
                if let Some(app) = w.upgrade() {
                    app.handle_menu(a);
                }
            }
        });
        self.host.set_on_app({
            let w = weak.clone();
            // 同じアプリは 1 回だけ。ファイルの読み書きはキーの処理を待たせないように別のスレッドで
            let seen = Mutex::new(std::collections::HashSet::new());
            move |name| {
                if !lock(&seen).insert(name.to_string()) {
                    return;
                }
                let (w, name) = (w.clone(), name.to_string());
                let spawned = std::thread::Builder::new().name("recent-apps".into()).spawn(move || {
                    if let Some(app) = w.upgrade() {
                        // 2 つのアプリが同時に来ても片方が消えないように
                        let _g = lock(&app.recent_lock);
                        if let Err(e) = app.store.add_recent_app(&name) {
                            (app.log)(&format!("使ったアプリを保存できない: {e}"));
                        }
                    }
                });
                drop(spawned);
            }
        });
        self.apply(true);
        let w = weak;
        let spawned = std::thread::Builder::new().name("store".into()).spawn(move || {
            let mut tick = 0u64;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let Some(app) = w.upgrade() else { return };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if app.store.version() != *lock(&app.known) {
                        app.apply(false);
                    }
                    tick += 1;
                    if tick.is_multiple_of(15) {
                        app.save();
                    }
                }));
                if r.is_err() {
                    (app.log)("設定の読み直し・保存: 落ちた");
                }
            }
        });
        if let Err(e) = spawned {
            (self.log)(&format!("見張りのスレッドを起こせない: {e}"));
        }
    }

    /// 設定・辞書を読んでエンジンに入れる。学習は最初の 1 回だけファイルから読む（あとはエンジンが持つものを保存する）。
    /// 設定が読めなければ（`\u` の形が壊れているなど）今のまま。読み直す目印は進める（直すまで繰り返さない）
    pub fn apply(&self, first: bool) {
        let _g = lock(&self.save_lock);
        *lock(&self.known) = self.store.version();
        let s = match self.store.load_settings() {
            Ok(s) => s,
            Err(e) => {
                (self.log)(&format!("設定を読めない（今のまま）: {e}"));
                return;
            }
        };
        *lock(&self.settings) = s.clone();
        let dictionary = kanade_dict::UserDictionary::parse(&self.store.read(&self.store.user_dictionary_file()));
        let snippets = kanade_dict::Snippets::parse(&self.store.read(&self.store.snippets_file()));
        let learning = if !s.learning {
            Some(None)
        } else if first || self.source.learning_text().is_none() {
            Some(Some(kanade_dict::LearningHistory::parse(&self.store.read(&self.store.learning_file()), 5000)))
        } else {
            None
        };
        self.host.locked(|st| {
            st.set_settings(s.engine_settings());
            self.source.set_user_dictionary(dictionary);
            st.set_snippets(snippets);
            if let Some(l) = learning {
                self.source.set_learning(l);
            }
        });
        if first && s.last_japanese {
            self.host.set_japanese(true);
        }
        self.host.set_toggles(s.toggles.clone());
        self.host.set_key_style(s.key_style);
        self.host.set_zenz_correct(s.zenz_mode == "CORRECT");
        self.host.set_start_mode(&s.start_mode);
        self.host.set_app_rules(kanade_engine::parse_app_rules(&s.app_rules));
        self.host.set_mac_switch_keys(&s.mac_switch_keys);
        self.host.set_remote_apps(&s.remote_apps);
        self.host.set_voice_keys(&s.voice_hold_keys, &s.voice_toggle_key);
        self.host.set_limited_apps(&s.input_log_limited_apps);
        self.apply_voice(&s);
        self.apply_input_log(&s);
        (self.log)(if first { "設定を読んだ" } else { "設定を読み直した" });
    }

    /// 音声の設定を入れる（Kotlin の `DesktopApp.apply`）。次の回・次の仕事から効く
    fn apply_voice(&self, s: &DesktopSettings) {
        if let Some(v) = lock(&self.voice).as_ref() {
            v.set_config(|c| {
                c.spoken_punctuation = s.spoken_punctuation;
                c.final_model = VoiceFinal::of(Some(&s.voice_final));
                c.final_model_en = VoiceFinal::english_of(Some(&s.voice_final_en));
            });
        }
        if let Some(f) = lock(&self.earcons).as_ref() {
            f.store(s.voice_sounds, Ordering::SeqCst);
        }
        self.host.set_voice_commands(s.voice_commands);
        self.host.set_continuous_idle_seconds(s.continuous_idle_seconds);
        self.host.set_voice_ui_english(ui::english());
    }

    /// 設定に合わせて、入力の記録の書き手を付け外しする
    fn apply_input_log(&self, s: &DesktopSettings) {
        let mut slot = lock(&self.log_writer);
        if s.input_log && slot.is_none() {
            let shared = self.settings.clone();
            let days = shared.clone();
            let mb = shared.clone();
            let w = Arc::new(InputLogWriter::with(
                self.store.input_log_dir(),
                Box::new(move || lock(&days).input_log_days as i64),
                Box::new(move || lock(&mb).input_log_max_mb as u64 * 1024 * 1024),
                jiff::tz::TimeZone::system(),
                true,
            ));
            let zenz = self.zenz;
            let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "mac" } else { "linux" };
            let build = std::env::var("KANADE_BUILD").unwrap_or_default();
            w.set_header(Some(Box::new(move || {
                let (mode, live) = {
                    let st = lock(&shared);
                    (st.zenz_mode.clone(), st.live_conversion)
                };
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
                InputEvent {
                    t: now,
                    ev: "start",
                    fields: vec![
                        ("v", 1i64.into()),
                        ("os", os.into()),
                        ("front", "desktop".into()),
                        ("build", build.as_str().into()),
                        ("zenz", LogValue::Bool(zenz)),
                        ("zenz_mode", mode.as_str().into()),
                        ("live", LogValue::Bool(live)),
                    ],
                }
            })));
            self.host.enable_input_log(w.clone());
            *slot = Some(w);
            (self.log)(&format!("入力の記録を始めた: {}", self.store.input_log_dir().display()));
        } else if !s.input_log && slot.is_some() {
            *slot = None;
            self.host.disable_input_log();
            (self.log)("入力の記録をやめた");
        }
    }

    /// 学習と、前回の日本語のオン/オフを保存する（変わったときだけ）。入力の記録の溜まりも書く
    pub fn save(&self) {
        let _g = lock(&self.save_lock);
        let learning = if self.source.take_learning_changed() { self.source.learning_text() } else { None };
        self.host.save_input_log();
        if let Some(l) = learning {
            if let Err(e) = write_atomic(&self.store.learning_file(), &l) {
                (self.log)(&format!("学習を保存できない: {e}"));
                self.source.mark_learning_changed();
            }
        }
        let japanese = self.host.is_japanese();
        let changed = {
            let mut st = lock(&self.settings);
            (japanese != st.last_japanese).then(|| {
                st.last_japanese = japanese;
                st.clone()
            })
        };
        if let Some(s) = changed {
            match self.store.save_settings(&s) {
                Ok(()) => *lock(&self.known) = self.store.version(),
                Err(e) => (self.log)(&format!("設定を保存できない: {e}")),
            }
        }
    }

    /// 終わるとき: 保存して、入力の記録の書き手を閉じ、作業のスレッドを止める。
    /// 作業のスレッドが時間内に終わらなければ false（FFI の中のまま普通に終えると落ちうる）
    pub fn shutdown(&self) -> bool {
        self.save();
        *lock(&self.log_writer) = None;
        self.host.disable_input_log();
        self.host.close()
    }

    /// タスクバーの入力の表示の右クリックのメニュー（DLL から届く）。設定の画面を、選んだものの画面で開く
    pub fn handle_menu(&self, action: &str) {
        let page = match action {
            "settings" => "input",
            "voice" => "voice",
            "user-dictionary" => "dictionary",
            "snippets" => "snippets",
            "import-android" => "backup",
            "log" => {
                self.open(&self.log_file);
                return;
            }
            _ => return,
        };
        if let Some(exe) = self.settings_exe.as_ref().filter(|e| e.exists()) {
            if let Err(e) = std::process::Command::new(exe).arg(page).spawn().map(reap) {
                (self.log)(&format!("設定の画面を開けない: {} {e}", exe.display()));
            }
        } else {
            // 設定の画面がない（開発中など）ときは、ファイルをエディタで開く
            (self.log)(&format!("設定の画面がない: {:?}", self.settings_exe));
            self.open(&match page {
                "dictionary" => self.store.user_dictionary_file(),
                "snippets" => self.store.snippets_file(),
                _ => self.store.settings_file(),
            });
        }
    }

    /// 設定の画面からの頼みごと
    pub fn handle_admin(&self, command: &str, argument: &str) -> (bool, String) {
        match command {
            "import-android" => match self.store.import_android(Path::new(argument)) {
                Ok(r) => {
                    self.apply(false);
                    let settings = ui::t("admin.import_settings", &[("count", &r.settings)]);
                    let files = ui::t("admin.import_files", &[("count", &r.files)]);
                    (true, ui::t("admin.import_done", &[("settings", &settings), ("files", &files)]))
                }
                Err(e) => (false, e),
            },
            "export-android" => match self.store.export_android(Path::new(argument)) {
                Ok(()) => (true, ui::t("admin.export_done", &[("path", &argument)])),
                Err(e) => (false, e),
            },
            "clear-learning" => {
                self.source.clear_learning(5000);
                self.save();
                (true, ui::t("admin.learning_reset", &[]))
            }
            "clear-input-log" => {
                // 書き手が動いていなくても、ファイルは消す
                let n = self.host.clear_input_log(&self.store.input_log_dir());
                (true, ui::t("admin.input_log_deleted", &[("count", &n)]))
            }
            _ => (false, ui::t("admin.unknown_command", &[("command", &command)])),
        }
    }

    /// エディタで開く（保存するとエンジンが読み直す）
    fn open(&self, file: &Path) {
        let r = if cfg!(windows) {
            std::process::Command::new("notepad.exe").arg(file).spawn()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg("-t").arg(file).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(file).spawn()
        };
        if let Err(e) = r.map(reap) {
            (self.log)(&format!("開けない: {} {e}", file.display()));
        }
    }
}

/// 起こした画面の終わりを待つ（待たないと Linux・macOS ではゾンビが残る）
fn reap(mut child: std::process::Child) {
    let _ = std::thread::Builder::new().name("reap".into()).spawn(move || {
        let _ = child.wait();
    });
}
