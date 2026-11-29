//! 入力の記録の付け外し（Host ⇔ kanade-log）。キーを打つと出来事が日ごとのファイルに入り、外した後は入らない
use kanade_dict::EmojiShortcodes;
use kanade_engine::{Engine, EngineSettings, FakeSource, InputEvent, LogValue};
use kanade_host::{Client, Host};
use kanade_log::{InputLogWriter, TimeZone};
use kanade_text::u16s;
use std::sync::{Arc, Mutex};

struct C(Mutex<Vec<String>>);
impl Client for C {
    fn id(&self) -> u32 {
        1
    }
    fn send(&self, l: Vec<String>) {
        self.0.lock().unwrap().extend(l);
    }
}

fn host() -> Host {
    let s = EngineSettings {
        full_width_symbols: true,
        live_conversion: true,
        candidate_count: 10,
        punctuation: u16s("、。"),
        pair_brackets: true,
        prediction: false,
        prediction_count: 5,
        emoji_shortcodes: true,
        emoji_prefix: b':' as u16,
        emoji_prefix_twice: false,
    };
    Host::with_clock(
        Engine::new(s, Some(Arc::new(FakeSource::new(true))), EmojiShortcodes::default_table()),
        Arc::new(|| 1_700_000_000_000),
    )
}

fn keys(h: &Host, c: &Arc<dyn Client>, chars: &str) {
    for (i, ch) in chars.chars().enumerate() {
        let v = ch.to_ascii_uppercase() as u32;
        h.on_line(c, &format!("key\t{}\td\t{v}\t{}\t0\t0", i * 2 + 1, ch as u32));
        h.on_line(c, &format!("key\t{}\tu\t{v}\t0\t0\t0", i * 2 + 2));
    }
}

fn all_lines(dir: &std::path::Path) -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut v: Vec<_> = rd.map(|e| e.unwrap().path()).collect();
        v.sort();
        for p in v {
            out.extend(std::fs::read_to_string(p).unwrap().lines().map(String::from));
        }
    }
    out
}

#[test]
fn enable_records_and_disable_stops() {
    let dir = std::env::temp_dir().join(format!("kanade-host-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = host();
    let c: Arc<dyn Client> = Arc::new(C(Mutex::default()));
    for l in ["hello\t1\t1235\tfake", "focus\t1", "field\tnormal\tcom.example.notes\ttext"] {
        h.on_line(&c, l);
    }
    // 付ける前のキーは残らない
    h.on_line(&c, "key\t1\td\t32\t0\t2\t0");
    h.on_line(&c, "key\t2\tu\t32\t0\t2\t0");

    let w = Arc::new(InputLogWriter::with(&dir, Box::new(|| 90), Box::new(|| 1 << 30), TimeZone::UTC, false));
    w.set_header(Some(Box::new(|| InputEvent { t: 0, ev: "start", fields: vec![("v", LogValue::Int(1)), ("front", "desktop".into())] })));
    h.enable_input_log(w.clone());
    keys(&h, &c, "ka");
    h.on_line(&c, "key\t101\td\t13\t0\t0\t0"); // Enter で確定
    h.save_input_log();
    let lines = all_lines(&dir);
    assert!(lines[0].starts_with(r#"{"t":0,"ev":"start","v":1,"front":"desktop"}"#), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("\"ev\":\"commit\"")), "{lines:?}");
    let n = lines.len();

    h.disable_input_log();
    keys(&h, &c, "ki");
    h.on_line(&c, "key\t201\td\t13\t0\t0\t0");
    h.save_input_log();
    assert_eq!(all_lines(&dir).len(), n, "外した後は増えない");
    assert_eq!(h.clear_input_log(&dir), 1);
    assert!(all_lines(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
