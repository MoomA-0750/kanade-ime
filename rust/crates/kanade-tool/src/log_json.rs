//! 入力の記録の JSON の書き出し（`testdata/golden/log-json.txt`）を Rust の `kanade-log` とバイトで比べる。
//! Kotlin は engine-log.jsonl の場面の全出来事と手書きの出来事 5 つを `toJson()` にした行を書いた（GoldenLog.handWritten）。
//! Rust は同じ場面を流して出た出来事を `encode_event` にして、手書きの 5 つを足し、行ごとに比べる

use crate::golden::{apply, new_engine};
use kanade_engine::{InputEvent, LogValue};
use kanade_log::encode_event;
use kanade_text::U16String;
use serde_json::Value;
use std::path::Path;

fn s(x: &[u16]) -> LogValue {
    LogValue::Str(x.to_vec())
}

fn t(x: &str) -> LogValue {
    LogValue::Str(x.encode_utf16().collect())
}

fn ev(t: i64, ev: &'static str, fields: Vec<(&'static str, LogValue)>) -> InputEvent {
    InputEvent { t, ev, fields }
}

/// Kotlin の `GoldenLog.handWritten` と同じ内容
fn hand_written() -> Vec<InputEvent> {
    let ctl: U16String = (0u16..0x20).chain([0x7f, b'"' as u16, b'\\' as u16, b'/' as u16]).collect();
    let mut emoji: U16String = "🚀は".encode_utf16().collect();
    emoji.push(0xD83D);
    let mut mixed: U16String = vec![0xD83D];
    mixed.extend("あ".encode_utf16());
    let lone: U16String = vec![0xDE80, b'x' as u16];
    vec![
        ev(1_700_000_000_000, "commit", vec![("seq", LogValue::Int(1)), ("text", t("a\u{2028}b\u{2029}c")), ("app", t("x\ty\nz\r"))]),
        ev(-5, "ctl", vec![("text", s(&ctl)), ("empty", t(""))]),
        ev(0, "emoji", vec![("text", s(&emoji)), ("lone", s(&lone)), ("mixed", s(&mixed))]),
        ev(
            9,
            "types",
            vec![
                ("n", LogValue::Int(0)),
                ("big", LogValue::Int(i64::MAX)),
                ("neg", LogValue::Int(i64::MIN)),
                ("i", LogValue::Int(-7)),
                ("yes", LogValue::Bool(true)),
                ("no", LogValue::Bool(false)),
                ("nil", LogValue::Null),
            ],
        ),
        ev(
            10,
            "nest",
            vec![
                (
                    "map",
                    LogValue::Map(vec![("k\"1", LogValue::List(vec![LogValue::Int(1), t("二"), LogValue::Null, LogValue::List(vec![]), LogValue::Map(vec![])]))]),
                ),
                ("list", LogValue::List(vec![LogValue::Bool(true), LogValue::Map(vec![("a", LogValue::Int(1))])])),
            ],
        ),
    ]
}

/// （比べた行数, 違いの説明）
pub fn check(root: &Path) -> Result<(usize, Vec<String>), String> {
    let dir = root.join("testdata/golden");
    let text = std::fs::read_to_string(dir.join("engine-log.jsonl")).map_err(|e| format!("engine-log.jsonl: {e}"))?;
    let mut events: Vec<InputEvent> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let j: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let mut e = new_engine(&j).map_err(|_| "engine-log の場面のエンジンを作れない".to_string())?;
        e.set_recording(j["record"].as_bool().unwrap_or(false));
        for st in j["steps"].as_array().ok_or("steps が無い")? {
            apply(&mut e, st)?;
            events.extend(e.drain_events());
        }
    }
    events.extend(hand_written());
    let want = std::fs::read(dir.join("log-json.txt")).map_err(|e| format!("log-json.txt: {e}"))?;
    let want_lines: Vec<&[u8]> = want.strip_suffix(b"\n").unwrap_or(&want).split(|b| *b == b'\n').collect();
    let mut diffs = Vec::new();
    if want_lines.len() != events.len() {
        diffs.push(format!("行数: Kotlin {} 対 Rust {}", want_lines.len(), events.len()));
    }
    for (i, (w, e)) in want_lines.iter().zip(&events).enumerate() {
        let got = encode_event(e);
        if got.as_bytes() != *w && diffs.len() < 10 {
            diffs.push(format!("{} 行目\n    Kotlin: {}\n    Rust:   {}", i + 1, String::from_utf8_lossy(w), got));
        }
    }
    Ok((want_lines.len().min(events.len()), diffs))
}
