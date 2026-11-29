//! Kotlin の `InputLogWriterTest` 8 つの写し
use jiff::civil::Date;
use jiff::tz::TimeZone;
use kanade_engine::{InputEvent, LogValue};
use kanade_log::{InputLogWriter, QUEUE_SIZE};
use std::path::PathBuf;

static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("kanade-log-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn day(s: &str) -> i64 {
    let d: Date = s.parse().unwrap();
    d.at(0, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp().as_millisecond() + 3_600_000
}

fn ev(t: i64, n: i64) -> InputEvent {
    InputEvent { t, ev: "commit", fields: vec![("seq", LogValue::Int(n)), ("text", "あ\"い\n".into())] }
}

fn writer(base: &std::path::Path, days: i64, mb: u64) -> InputLogWriter {
    InputLogWriter::with(base.join("input-log"), Box::new(move || days), Box::new(move || mb), TimeZone::UTC, false)
}

fn names(w: &InputLogWriter) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(w.dir()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn lines(p: PathBuf) -> Vec<String> {
    std::fs::read_to_string(p).unwrap().lines().map(String::from).collect()
}

#[test]
fn one_json_object_per_line() {
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    w.record(ev(day("2026-11-22"), 1));
    w.record(ev(day("2026-11-22"), 2));
    w.flush();
    let l = lines(w.dir().join("2026-11-22.jsonl"));
    assert_eq!(l.len(), 2);
    assert_eq!(l[0], format!(r#"{{"t":{},"ev":"commit","seq":1,"text":"あ\"い\n"}}"#, day("2026-11-22")));
}

#[test]
fn new_file_each_day_with_header() {
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    w.set_header(Some(Box::new(|| InputEvent { t: 0, ev: "start", fields: vec![("v", LogValue::Int(1))] })));
    w.record(ev(day("2026-11-22"), 0));
    w.record(ev(day("2026-11-23"), 0));
    w.flush();
    let a = lines(w.dir().join("2026-11-22.jsonl"));
    let c = lines(w.dir().join("2026-11-23.jsonl"));
    assert_eq!(a.len(), 2);
    assert!(a[0].contains("\"ev\":\"start\""));
    assert_eq!(c.len(), 2);
    assert!(c[0].contains("\"ev\":\"start\""));
}

#[test]
fn prune_by_days() {
    let b = tmp();
    let w = writer(&b, 10, 200 << 20);
    for d in ["2026-11-01", "2026-11-20", "2026-11-22"] {
        w.record(ev(day(d), 0));
    }
    w.flush();
    w.prune("2026-11-22".parse().unwrap());
    assert_eq!(names(&w), vec!["2026-11-20.jsonl", "2026-11-22.jsonl"]);
}

#[test]
fn prune_by_total_size_keeps_today() {
    let b = tmp();
    let w = writer(&b, 90, 1);
    let big: String = "x".repeat(700_000);
    for d in ["2026-11-20", "2026-11-21", "2026-11-22"] {
        w.record(InputEvent { t: day(d), ev: "commit", fields: vec![("text", big.as_str().into())] });
        w.flush();
    }
    w.prune("2026-11-22".parse().unwrap());
    assert_eq!(names(&w), vec!["2026-11-22.jsonl"]);
}

#[test]
fn record_never_blocks_and_counts_dropped() {
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    let t = day("2026-11-22");
    for i in 0..(QUEUE_SIZE + 50) {
        w.record(ev(t, i as i64));
    }
    w.flush();
    let l = lines(w.dir().join("2026-11-22.jsonl"));
    assert_eq!(l.len(), QUEUE_SIZE + 1);
    let last = l.last().unwrap();
    assert!(last.contains("\"ev\":\"dropped\"") && last.contains("\"n\":50"), "{last}");
}

#[cfg(unix)]
#[test]
fn permissions() {
    use std::os::unix::fs::PermissionsExt;
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    w.record(ev(day("2026-11-22"), 0));
    w.flush();
    let d = std::fs::metadata(w.dir()).unwrap().permissions().mode() & 0o777;
    let f = std::fs::metadata(w.dir().join("2026-11-22.jsonl")).unwrap().permissions().mode() & 0o777;
    assert_eq!((d, f), (0o700, 0o600));
}

#[test]
fn clear_all_and_stats() {
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    w.record(ev(day("2026-11-22"), 0));
    w.flush();
    assert_eq!(w.stats().0, 1);
    assert_eq!(w.clear_all(), 1);
    assert_eq!(w.stats().0, 0);
}

#[test]
fn background_thread_writes() {
    let b = tmp();
    let dir = b.join("input-log");
    let w = InputLogWriter::with(&dir, Box::new(|| 90), Box::new(|| 200 << 20), TimeZone::UTC, true);
    w.record(ev(day("2026-11-22"), 0));
    w.close();
    assert_eq!(lines(dir.join("2026-11-22.jsonl")).len(), 1);
}

#[test]
fn tail_returns_newest_lines() {
    let b = tmp();
    let w = writer(&b, 90, 200 << 20);
    for (d, n) in [("2026-11-21", 1), ("2026-11-22", 2), ("2026-11-22", 3)] {
        w.record(ev(day(d), n));
    }
    w.flush();
    let t = w.tail(2);
    assert_eq!(t.len(), 2);
    assert!(t[0].contains("\"seq\":2") && t[1].contains("\"seq\":3"));
}
