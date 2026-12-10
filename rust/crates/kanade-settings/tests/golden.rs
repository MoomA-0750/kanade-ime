//! Kotlin で録った設定の見本（testdata/settings。正本は desktop の DesktopSettingsGoldenTest）との一致

use kanade_settings::{ui, DesktopSettings, Store};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// 見本は Linux で録った（既定の確定のモデルは parakeet）。Windows の既定（whisper-small）でも同じ見本で比べられるよう、既定をそろえる。
/// OS ごとの既定は settings.rs の単体試験が確かめる
fn linux_defaults() {
    kanade_settings::settings::override_default_voice_final(Some("parakeet"));
    kanade_settings::settings::override_default_key_style(Some(kanade_host::winkey::KeyStyle::Pc));
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/settings")
}

fn files(sub: &str, ext: &str, skip: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir().join(sub))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.ends_with(ext) && (skip.is_empty() || !n.ends_with(skip))
        })
        .collect();
    v.sort();
    v
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t")
}

fn temp(tag: &str) -> Store {
    let d = std::env::temp_dir().join(format!("kanade-settings-golden-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    Store::new(d)
}

fn expected(p: &Path, ext_from: &str, ext_to: &str) -> String {
    let n = p.to_string_lossy();
    let e = PathBuf::from(format!("{}{ext_to}", n.strip_suffix(ext_from).unwrap()));
    fs::read_to_string(&e).unwrap_or_else(|_| panic!("記録が無い: {}", e.display()))
}

#[test]
fn properties_match_kotlin() {
    linux_defaults();
    let list = files("props", ".properties", "");
    assert!(list.len() >= 15);
    for f in list {
        let s = temp("p");
        fs::copy(&f, s.settings_file()).unwrap();
        let out = match s.load_settings() {
            Ok(d) => d.dump(),
            Err(_) => "ERROR\n".to_string(),
        };
        assert_eq!(out, expected(&f, ".properties", ".expected"), "{}", f.display());
        let _ = fs::remove_dir_all(&s.dir);
    }
}

#[test]
fn android_import_matches_kotlin() {
    linux_defaults();
    ui::set_english(false);
    let list = files("import", ".json", ".export.json");
    assert!(list.len() >= 8);
    for f in list {
        let s = temp("i");
        s.ensure_files().unwrap();
        let r = s.import_android(&f);
        let mut out = String::new();
        match &r {
            Ok(r) => out.push_str(&format!("result\t{}\t{}\n", r.settings, r.files)),
            Err(_) => out.push_str("result\tERROR\n"),
        }
        out.push_str(&s.load_settings().unwrap().dump());
        out.push_str(&format!("file\tuser_dictionary.txt\t{}\n", esc(&s.read(&s.user_dictionary_file()))));
        out.push_str(&format!("file\tsnippets.txt\t{}\n", esc(&s.read(&s.snippets_file()))));
        for n in ["user_dictionary.txt", "snippets.txt"] {
            out.push_str(&format!("bak\t{n}\t{}\n", s.dir.join(format!("{n}.bak")).exists()));
        }
        assert_eq!(out, expected(&f, ".json", ".expected"), "{}", f.display());
        if r.is_ok() {
            let exp = s.dir.join("export.json");
            s.export_android(&exp).unwrap();
            let mut mine: Value = serde_json::from_str(&fs::read_to_string(&exp).unwrap()).unwrap();
            mine["exportedAt"] = Value::from(0);
            let theirs: Value = serde_json::from_str(&expected(&f, ".json", ".export.json")).unwrap();
            assert_eq!(mine, theirs, "{} の書き出し", f.display());
        }
        let _ = fs::remove_dir_all(&s.dir);
    }
}

#[test]
fn saved_default_text_matches_kotlin() {
    linux_defaults();
    let kt = fs::read_to_string(dir().join("saved-default.properties.expected")).unwrap();
    let d = DesktopSettings { key_style: kanade_host::winkey::KeyStyle::Pc, voice_final: "parakeet".into(), ..DesktopSettings::default() };
    assert_eq!(d.to_properties_text(), kt);
}
