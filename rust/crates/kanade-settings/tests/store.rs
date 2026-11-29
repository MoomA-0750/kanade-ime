//! Kotlin の `DesktopStoreTest` の写し（7 つ）と、Rust 側の追加

use kanade_host::winkey::{KeyStyle, WinToggle};
use kanade_settings::{ui, DesktopSettings, Store};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kanade-settings-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn store(name: &str) -> Store {
    Store::new(tmp(name))
}

#[test]
fn settings_round_trip() {
    let s = store("rt");
    s.ensure_files().unwrap();
    assert_eq!(s.load_settings().unwrap(), DesktopSettings::default());
    let changed = DesktopSettings {
        full_width_symbols: false,
        punctuation: "，．".into(),
        voice_sounds: false,
        toggles: vec![WinToggle::CtrlSpace],
        key_style: KeyStyle::Mac,
        last_japanese: true,
        ui_language: "en".into(),
        ..DesktopSettings::default()
    };
    s.save_settings(&changed).unwrap();
    assert_eq!(s.load_settings().unwrap(), changed);
    assert!(s.read(&s.snippets_file()).contains("->"));
}

#[test]
fn ui_language_follows_display_when_auto() {
    assert!(!ui::is_english("auto", "ja"));
    assert!(ui::is_english("auto", "en"));
    assert!(ui::is_english("auto", "de"));
    assert!(!ui::is_english("ja", "en"));
    assert!(ui::is_english("en", "ja"));
}

const BACKUP: &str = r#"
{"format":"kanade-settings","version":1,"exportedAt":0,
 "prefs":{
   "live_conversion":{"type":"boolean","value":false},
   "punctuation":{"type":"string","value":"、．"},
   "toggle_triggers":{"type":"stringSet","value":["CTRL_SPACE","RIGHT_ALT_TAP"]},
   "soft_keyboard":{"type":"string","value":"auto"}
 },
 "files":{"user_dictionary.txt":"めーる me@example.com\n","snippets.txt":"@@ me@example.com\n"}}
"#;

#[test]
fn imports_android_backup() {
    let s = store("imp");
    s.ensure_files().unwrap();
    let json = s.dir.join("backup.json");
    fs::write(&json, BACKUP).unwrap();
    let r = s.import_android(&json).unwrap();
    assert_eq!((r.settings, r.files), (3, 2));
    let l = s.load_settings().unwrap();
    assert!(!l.live_conversion);
    assert_eq!(l.punctuation, "、．");
    assert_eq!(l.toggles, vec![WinToggle::CtrlSpace, WinToggle::RightAltTap]);
    assert_eq!(s.read(&s.user_dictionary_file()), "めーる me@example.com\n");
    // 前の中身は .bak に残る
    assert!(fs::read_to_string(s.dir.join("user_dictionary.txt.bak")).unwrap().contains("Kanade"));
}

#[test]
fn export_then_import() {
    let a = store("exp-a");
    a.ensure_files().unwrap();
    a.save_settings(&DesktopSettings {
        live_conversion: false,
        punctuation: "，．".into(),
        pair_brackets: false,
        emoji_shortcodes: false,
        emoji_prefix: ";".into(),
        emoji_prefix_twice: true,
        zenz_mode: "RERANK".into(),
        start_mode: "ENGLISH".into(),
        voice_commands: false,
        continuous_idle_seconds: 120,
        toggles: vec![WinToggle::F13],
        ..DesktopSettings::default()
    })
    .unwrap();
    a.write(&a.user_dictionary_file(), "かなで Kanade\nもあ MoomA\n").unwrap();
    let json = a.dir.join("out.json");
    a.export_android(&json).unwrap();
    let b = store("exp-b");
    b.ensure_files().unwrap();
    b.import_android(&json).unwrap();
    let s = b.load_settings().unwrap();
    assert!(!s.live_conversion && !s.pair_brackets && !s.emoji_shortcodes && !s.voice_commands);
    assert_eq!(s.emoji_prefix, ";");
    assert!(s.emoji_prefix_twice);
    assert_eq!((s.zenz_mode.as_str(), s.start_mode.as_str(), s.continuous_idle_seconds), ("RERANK", "ENGLISH", 120));
    assert_eq!(s.punctuation, "，．");
    assert_eq!(s.toggles, vec![WinToggle::F13]);
    assert_eq!(b.read(&b.user_dictionary_file()), "かなで Kanade\nもあ MoomA\n");
}

/// 表示の言語・英語のモデル・録音キーも持ち出せる。Android 版には source=desktop で知らせる
#[test]
fn desktop_only_settings_travel() {
    let a = store("dt-a");
    a.ensure_files().unwrap();
    a.save_settings(&DesktopSettings {
        ui_language: "en".into(),
        voice_final_en: "whisper-turbo".into(),
        voice_hold_keys: "F9,Super_R".into(),
        voice_toggle_key: String::new(),
        ..DesktopSettings::default()
    })
    .unwrap();
    let json = a.dir.join("out.json");
    a.export_android(&json).unwrap();
    let root: Value = serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(root["source"], "desktop");
    assert!(root["prefs"].get("voice_hold_keys").is_none());
    let b = store("dt-b");
    b.ensure_files().unwrap();
    b.import_android(&json).unwrap();
    let s = b.load_settings().unwrap();
    assert_eq!(s.ui_language, "en");
    assert_eq!(s.voice_final_en, "whisper-turbo");
    assert_eq!(s.voice_hold_keys, "F9,Super_R");
    assert_eq!(s.voice_toggle_key, "");
}

#[test]
fn rejects_other_files() {
    let s = store("rej");
    let json = s.dir.join("other.json");
    fs::write(&json, r#"{"format":"other"}"#).unwrap();
    assert!(s.import_android(&json).is_err());
    fs::write(&json, "not json").unwrap();
    assert!(s.import_android(&json).is_err());
    fs::write(&json, r#"{"format":"kanade-settings","version":2}"#).unwrap();
    assert!(s.import_android(&json).is_err());
}

#[test]
fn linux_voice_settings_round_trip() {
    let s = store("lv");
    s.ensure_files().unwrap();
    let d = s.load_settings().unwrap();
    assert_eq!(d.voice_final_en, "parakeet-en");
    assert_eq!(d.voice_hold_keys, "F12,Alt_R");
    assert_eq!(d.voice_toggle_key, "Control+Alt+space");
    s.save_settings(&DesktopSettings { voice_final_en: "whisper-turbo".into(), voice_hold_keys: "F9, Alt_R".into(), voice_toggle_key: String::new(), ..d.clone() }).unwrap();
    let back = s.load_settings().unwrap();
    assert_eq!(back.voice_final_en, "whisper-turbo");
    assert_eq!(back.voice_hold_keys, "F9,Alt_R");
    assert_eq!(back.voice_toggle_key, "");
    // 日本語だけのモデルは英語には選べない
    s.save_settings(&DesktopSettings { voice_final_en: "parakeet".into(), ..d }).unwrap();
    assert_eq!(s.load_settings().unwrap().voice_final_en, "parakeet-en");
}

#[test]
fn hand_edited_file_and_failures() {
    let s = store("hand");
    s.ensure_files().unwrap();
    fs::write(s.settings_file(), "# 手で書いた\nlive_conversion = false\n  punctuation:\\u3001\\uff0e\nzenz_mode=rerank\ncontinuous_idle_seconds=45\ninput_log_days=0\ntoggle_triggers = F13 , bogus,CTRL_SPACE\nremote_apps=a.b,\\\n  c.d\n").unwrap();
    let l = s.load_settings().unwrap();
    assert!(!l.live_conversion);
    assert_eq!(l.punctuation, "、．");
    assert_eq!(l.zenz_mode, "RERANK");
    assert_eq!(l.continuous_idle_seconds, 60);
    assert_eq!(l.input_log_days, 90);
    assert_eq!(l.toggles, vec![WinToggle::F13, WinToggle::CtrlSpace]);
    assert_eq!(l.remote_apps, "a.b,c.d");
    // 壊れた \u は読めない（呼ぶ側は今の設定のまま）
    fs::write(s.settings_file(), "live_conversion=\\u00zz\n").unwrap();
    assert!(s.load_settings().is_err());
}

#[test]
fn version_changes_when_files_change() {
    let s = store("ver");
    assert_eq!(s.version(), vec![0, 0, 0]);
    s.ensure_files().unwrap();
    assert!(s.version().iter().all(|v| *v > 0));
}
