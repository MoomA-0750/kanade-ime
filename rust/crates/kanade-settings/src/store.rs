//! 設定・ユーザー辞書・スニペット・学習の保存先と、Android の書き出しの読み書き（Kotlin の `DesktopStore`）。
//! どれも人がテキストエディタで編集できるテキストにして、エンジンは変更を見て読み直す。書式は Android 版と同じ

use crate::settings::*;
use crate::ui;
use kanade_host::winkey::WinToggle;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const DEFAULT_USER_DICTIONARY: &str = "かなで Kanade\nでっくす DeX\n";
pub const DEFAULT_SNIPPETS: &str = "-> →\n<- ←\n=> ⇒\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportResult {
    pub settings: usize,
    pub files: usize,
}

/// `recent-apps.txt` に残すアプリの数
const RECENT_APPS: usize = 40;

pub struct Store {
    pub dir: PathBuf,
}

/// Windows は `%APPDATA%\Kanade`、macOS は `~/Library/Application Support/Kanade`、Linux は `$XDG_CONFIG_HOME/kanade`（ふつうは `~/.config/kanade`）
pub fn default_dir() -> PathBuf {
    if let Some(a) = std::env::var_os("APPDATA").filter(|s| !s.is_empty()) {
        return PathBuf::from(a).join("Kanade");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/Kanade");
    }
    std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()).map_or_else(|| home.join(".config"), PathBuf::from).join("kanade")
}

/// 消えないように、一時ファイルに書いてから置き換える
pub fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(p) = file.parent() {
        fs::create_dir_all(p)?;
    }
    // 同時に書く者（エンジンの保存・admin・設定の画面）と一時ファイルが重ならないよう、名前を一意にする。
    // rename は置き換えなので、本体を消してからやり直すことはしない（同時書き込みで本体が消えるため）
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".tmp{}-{}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text)?;
    // Windows は、ウイルス対策などが相手を開いている一瞬だけ置き換えが断られるので、少し待ってやり直す
    let mut done = fs::rename(&tmp, file);
    for _ in 0..5 {
        match &done {
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(20));
                done = fs::rename(&tmp, file);
            }
            _ => break,
        }
    }
    done.inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn not_kanade() -> String {
    ui::t("settings_file.not_kanade", &[])
}

/// org.json の `optInt`（数・数の文字列を整数に。だめなら 0）
fn opt_int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().map_or(0, |f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<f64>().map_or(0, |f| f as i64),
        _ => 0,
    }
}

/// org.json の `optString`（文字列以外は文字の形に直す）
fn opt_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    pub fn default_location() -> Store {
        Store::new(default_dir())
    }

    pub fn settings_file(&self) -> PathBuf {
        self.dir.join("settings.properties")
    }

    pub fn user_dictionary_file(&self) -> PathBuf {
        self.dir.join("user_dictionary.txt")
    }

    pub fn snippets_file(&self) -> PathBuf {
        self.dir.join("snippets.txt")
    }

    pub fn learning_file(&self) -> PathBuf {
        self.dir.join("learning.txt")
    }

    /// 入力の記録の置き場（日ごとの `YYYY-MM-DD.jsonl`）
    /// 設定の画面で選べるように、使ったアプリの名前を新しい順に覚える（名前だけ。タイトルは残さない）
    pub fn recent_apps_file(&self) -> PathBuf {
        self.dir.join("recent-apps.txt")
    }

    pub fn add_recent_app(&self, app: &str) -> std::io::Result<()> {
        let name = app.trim().replace('\n', " ");
        let text = self.read(&self.recent_apps_file());
        let now: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if name.is_empty() || now.contains(&name.as_str()) {
            return Ok(());
        }
        let out: String = std::iter::once(name.as_str()).chain(now).take(RECENT_APPS).map(|l| format!("{l}\n")).collect();
        write_atomic(&self.recent_apps_file(), &out)
    }

    pub fn input_log_dir(&self) -> PathBuf {
        self.dir.join("input-log")
    }

    /// 初めてのときに例を書いておく（Android 版の初めの中身と同じ）
    pub fn ensure_files(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        if !self.user_dictionary_file().exists() {
            self.write(&self.user_dictionary_file(), DEFAULT_USER_DICTIONARY)?;
        }
        if !self.snippets_file().exists() {
            self.write(&self.snippets_file(), DEFAULT_SNIPPETS)?;
        }
        if !self.settings_file().exists() {
            self.save_settings(&DesktopSettings::default())?;
        }
        Ok(())
    }

    /// 設定を読む。ファイルが無ければ既定。読めない（`\u` の形が壊れている）ときは `Err`（呼ぶ側は今の設定を保つ）
    pub fn load_settings(&self) -> Result<DesktopSettings, String> {
        let f = self.settings_file();
        if !f.exists() {
            return Ok(DesktopSettings::default());
        }
        let bytes = fs::read(&f).map_err(|e| e.to_string())?;
        DesktopSettings::parse(&String::from_utf8_lossy(&bytes))
    }

    pub fn save_settings(&self, s: &DesktopSettings) -> std::io::Result<()> {
        self.write(&self.settings_file(), &s.to_properties_text())
    }

    pub fn read(&self, file: &Path) -> String {
        fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    }

    pub fn write(&self, file: &Path, text: &str) -> std::io::Result<()> {
        write_atomic(file, text)
    }

    /// 変わったかを見るための目印（更新時刻 ms。無ければ 0）
    pub fn version(&self) -> Vec<i64> {
        [self.settings_file(), self.user_dictionary_file(), self.snippets_file()]
            .iter()
            .map(|f| fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64))
            .collect()
    }

    /// Android 版の「設定の書き出し」のファイル（kanade-settings-*.json）を読む。Windows でも意味のある設定と、ユーザー辞書・スニペットを取り込む。
    /// 今のユーザー辞書・スニペットは `.bak` に残してから置き換える
    pub fn import_android(&self, json: &Path) -> Result<ImportResult, String> {
        let text = fs::read(json).map_err(|e| e.to_string()).map(|b| String::from_utf8_lossy(&b).into_owned())?;
        let root: Value = serde_json::from_str(&text).ok().filter(Value::is_object).ok_or_else(not_kanade)?;
        if root.get("format").map(opt_string).unwrap_or_default() != "kanade-settings" {
            return Err(not_kanade());
        }
        if opt_int(root.get("version")) > 1 {
            return Err(ui::t("settings_file.newer_version", &[]));
        }
        let empty = Map::new();
        let prefs = root.get("prefs").and_then(Value::as_object).unwrap_or(&empty);
        let value = |key: &str| prefs.get(key).and_then(Value::as_object).and_then(|o| o.get("value"));
        let now = self.load_settings()?;
        let mut count = 0usize;
        let mut take = |key: &str, convert: &dyn Fn(&Value) -> Option<Result<TakeValue, String>>| -> Result<Option<TakeValue>, String> {
            match value(key).and_then(convert) {
                None => Ok(None),
                Some(r) => {
                    let v = r?;
                    count += 1;
                    Ok(Some(v))
                }
            }
        };
        let s = &now;
        let b = |v: &Value| v.as_bool().map(|x| Ok(TakeValue::B(x)));
        let st = |ok: fn(&str) -> bool| move |v: &Value| v.as_str().filter(|x| ok(x)).map(|x| Ok(TakeValue::S(x.to_string())));
        let mut o = s.clone();
        macro_rules! tb {
            ($key:expr, $field:ident) => {
                if let Some(TakeValue::B(v)) = take($key, &b)? {
                    o.$field = v;
                }
            };
        }
        macro_rules! ts {
            ($key:expr, $field:ident, $ok:expr) => {
                if let Some(TakeValue::S(v)) = take($key, &st($ok))? {
                    o.$field = v;
                }
            };
        }
        tb!(KEY_FULL_WIDTH, full_width_symbols);
        tb!(KEY_LIVE, live_conversion);
        ts!(KEY_PUNCTUATION, punctuation, |x| x.encode_utf16().count() == 2);
        tb!(KEY_PAIR_BRACKETS, pair_brackets);
        tb!(KEY_EMOJI, emoji_shortcodes);
        ts!(KEY_EMOJI_PREFIX, emoji_prefix, |x| emoji_prefix_or_null(x).is_some());
        tb!(KEY_EMOJI_TWICE, emoji_prefix_twice);
        ts!(KEY_ZENZ_MODE, zenz_mode, |x| ZENZ_MODES.contains(&x));
        ts!(KEY_START_MODE, start_mode, |x| START_MODES.contains(&x));
        if let Some(TakeValue::S(v)) = take(KEY_REMOTE_APPS, &|v| v.as_str().map(|x| Ok(TakeValue::S(x.to_string()))))? {
            o.remote_apps = v;
        }
        ts!(KEY_MAC_SWITCH_KEYS, mac_switch_keys, |x| MAC_SWITCH_KEYS.contains(&x));
        let toggles = take(KEY_TRIGGERS, &|v| {
            v.as_array().map(|arr| {
                let mut out = Vec::new();
                for e in arr {
                    // org.json の getString: 文字列でなければ例外
                    let n = e.as_str().ok_or_else(|| "JSONArray[] is not a string.".to_string())?;
                    out.extend(WinToggle::parse(n));
                }
                Ok(TakeValue::T(out))
            })
        })?;
        if let Some(TakeValue::T(v)) = toggles {
            o.toggles = crate::settings::dedup_toggles(v);
        }
        tb!(KEY_SPOKEN_PUNCT, spoken_punctuation);
        tb!(KEY_VOICE_SOUNDS, voice_sounds);
        tb!(KEY_VOICE_COMMANDS, voice_commands);
        let idle = take(KEY_CONTINUOUS_IDLE, &|v| {
            let n = v.as_number()?;
            let i = n.as_i64().map_or_else(|| n.as_f64().unwrap_or(0.0) as i32, |i| i as i32);
            CONTINUOUS_IDLES.contains(&i).then_some(Ok(TakeValue::I(i)))
        })?;
        if let Some(TakeValue::I(v)) = idle {
            o.continuous_idle_seconds = v;
        }
        tb!(KEY_LEARNING, learning);
        ts!(KEY_VOICE_FINAL, voice_final, |x| VOICE_FINALS.iter().any(|(i, _)| *i == x));
        // Windows・Linux・macOS だけの項目（Android 版は持たないので、prefs ではなく "desktop" に入れる）
        if let Some(d) = root.get("desktop").and_then(Value::as_object) {
            let mut c = count;
            let mut dstr = |key: &str, ok: &dyn Fn(&str) -> Option<String>| -> Option<String> {
                let v = ok(&opt_string(d.get(key)?))?;
                c += 1;
                Some(v)
            };
            if let Some(v) = dstr(KEY_APP_RULES, &|x| Some(x.to_string())) {
                o.app_rules = v;
            }
            if let Some(v) = dstr(KEY_UI_LANGUAGE, &|x| UI_LANGUAGES.contains(&x).then(|| x.to_string())) {
                o.ui_language = v;
            }
            if let Some(v) = dstr(KEY_VOICE_FINAL_EN, &|x| VOICE_FINALS.iter().any(|(i, en)| *i == x && *en).then(|| x.to_string())) {
                o.voice_final_en = v;
            }
            if let Some(v) = dstr(KEY_VOICE_HOLD, &|x| Some(key_list(x))) {
                o.voice_hold_keys = v;
            }
            if let Some(v) = dstr(KEY_VOICE_TOGGLE, &|x| Some(key_list(x))) {
                o.voice_toggle_key = v;
            }
            count = c;
        }
        let empty_files = Map::new();
        let files = root.get("files").and_then(Value::as_object).unwrap_or(&empty_files);
        let mut file_count = 0;
        for (name, target) in [("user_dictionary.txt", self.user_dictionary_file()), ("snippets.txt", self.snippets_file())] {
            let Some(content) = files.get(name).map(opt_string) else { continue };
            if target.exists() {
                let mut bak = target.as_os_str().to_owned();
                bak.push(".bak");
                fs::copy(&target, PathBuf::from(bak)).map_err(|e| e.to_string())?;
            }
            self.write(&target, &content).map_err(|e| e.to_string())?;
            file_count += 1;
        }
        self.save_settings(&o).map_err(|e| e.to_string())?;
        Ok(ImportResult { settings: count, files: file_count })
    }

    /// Android 版の「設定の読み込み」で読める形（kanade-settings の JSON）で書き出す。項目名と型は Android 版と同じ。
    /// Windows・Linux・macOS だけの項目（アプリごとの打ち始め・表示の言語・英語のモデル・録音キー）は `desktop` に入れる。
    /// 学習・前回の日本語のオン/オフ・キーの割り当て（`key_style`）は入れない
    pub fn export_android(&self, json: &Path) -> Result<(), String> {
        let s = self.load_settings()?;
        let entry = |t: &str, v: Value| json!({"type": t, "value": v});
        let mut toggles: Vec<&str> = s.toggles.iter().map(|t| t.name()).collect();
        toggles.sort();
        let mut prefs = Map::new();
        for (k, v) in [
            (KEY_FULL_WIDTH, entry("boolean", json!(s.full_width_symbols))),
            (KEY_LIVE, entry("boolean", json!(s.live_conversion))),
            (KEY_PUNCTUATION, entry("string", json!(s.punctuation))),
            (KEY_PAIR_BRACKETS, entry("boolean", json!(s.pair_brackets))),
            (KEY_EMOJI, entry("boolean", json!(s.emoji_shortcodes))),
            (KEY_EMOJI_PREFIX, entry("string", json!(s.emoji_prefix))),
            (KEY_EMOJI_TWICE, entry("boolean", json!(s.emoji_prefix_twice))),
            (KEY_ZENZ_MODE, entry("string", json!(s.zenz_mode))),
            (KEY_START_MODE, entry("string", json!(s.start_mode))),
            (KEY_MAC_SWITCH_KEYS, entry("string", json!(s.mac_switch_keys))),
            (KEY_REMOTE_APPS, entry("string", json!(s.remote_apps))),
            (KEY_TRIGGERS, entry("stringSet", json!(toggles))),
            (KEY_SPOKEN_PUNCT, entry("boolean", json!(s.spoken_punctuation))),
            (KEY_VOICE_SOUNDS, entry("boolean", json!(s.voice_sounds))),
            (KEY_VOICE_COMMANDS, entry("boolean", json!(s.voice_commands))),
            (KEY_CONTINUOUS_IDLE, entry("int", json!(s.continuous_idle_seconds))),
            (KEY_LEARNING, entry("boolean", json!(s.learning))),
            (KEY_VOICE_FINAL, entry("string", json!(s.voice_final))),
        ] {
            prefs.insert(k.to_string(), v);
        }
        let mut files = Map::new();
        if self.user_dictionary_file().exists() {
            files.insert("user_dictionary.txt".into(), json!(self.read(&self.user_dictionary_file())));
        }
        if self.snippets_file().exists() {
            files.insert("snippets.txt".into(), json!(self.read(&self.snippets_file())));
        }
        let desktop = json!({
            KEY_APP_RULES: s.app_rules,
            KEY_UI_LANGUAGE: s.ui_language,
            KEY_VOICE_FINAL_EN: s.voice_final_en,
            KEY_VOICE_HOLD: s.voice_hold_keys,
            KEY_VOICE_TOGGLE: s.voice_toggle_key,
        });
        let now_ms = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let root = json!({
            "format": "kanade-settings",
            "version": 1,
            "exportedAt": now_ms,
            // Android 版はこれを見て、ファイルに無い項目を今のまま残す
            "source": "desktop",
            "prefs": prefs,
            "desktop": desktop,
            "files": files,
        });
        let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
        self.write(json, &text).map_err(|e| e.to_string())
    }
}

enum TakeValue {
    B(bool),
    S(String),
    I(i32),
    T(Vec<WinToggle>),
}
