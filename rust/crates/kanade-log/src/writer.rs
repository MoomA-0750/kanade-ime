//! `InputLogWriter`（Kotlin 版と 1:1）。`record` は待たない（待ち行列に入れるだけ。あふれたら捨てて数える）。
//! 別のスレッドが 2 秒ごと・256 件ごとにまとめて書く。ファイルは 0600、フォルダーは 0700（Unix）

use crate::json::encode_event;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use kanade_engine::{InputEvent, LogValue};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

pub const QUEUE_SIZE: usize = 4096;
pub const BATCH: usize = 256;
/// 1 日のファイルがこれを超えたら、その日はもう書かない
pub const DAY_LIMIT: u64 = 20 * 1024 * 1024;

type Header = Box<dyn Fn() -> InputEvent + Send + Sync>;
type Limit<T> = Box<dyn Fn() -> T + Send + Sync>;

struct Inner {
    dir: PathBuf,
    keep_days: Limit<i64>,
    max_bytes: Limit<u64>,
    zone: TimeZone,
    queue: Mutex<VecDeque<InputEvent>>,
    wake: Condvar,
    dropped: AtomicU64,
    /// ファイルの操作の錠（中身は今開いている日）
    io: Mutex<Option<Date>>,
    closed: AtomicBool,
    header: Mutex<Option<Header>>,
}

pub struct InputLogWriter {
    inner: Arc<Inner>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl InputLogWriter {
    /// 既定（90 日・200MB・システムの時刻帯・書くスレッドあり）
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::with(dir, Box::new(|| 90), Box::new(|| 200 * 1024 * 1024), TimeZone::system(), true)
    }

    /// `start_thread` が false なら書くスレッドを起こさない（試験用。[`flush`](Self::flush) で書く）
    pub fn with(dir: impl Into<PathBuf>, keep_days: Limit<i64>, max_bytes: Limit<u64>, zone: TimeZone, start_thread: bool) -> Self {
        let inner = Arc::new(Inner {
            dir: dir.into(),
            keep_days,
            max_bytes,
            zone,
            queue: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            dropped: AtomicU64::new(0),
            io: Mutex::new(None),
            closed: AtomicBool::new(false),
            header: Mutex::new(None),
        });
        let thread = start_thread.then(|| {
            let i = inner.clone();
            std::thread::Builder::new().name("input-log".into()).spawn(move || i.run()).expect("input-log thread")
        });
        InputLogWriter { inner, thread: Mutex::new(thread) }
    }

    pub fn dir(&self) -> &Path {
        &self.inner.dir
    }

    /// ファイルの頭に 1 行入れる出来事（`start`）。日が変わって新しいファイルを開くたびに書く
    pub fn set_header(&self, h: Option<Header>) {
        *lock(&self.inner.header) = h;
    }

    /// 待たずに入れる。入らなければ捨てて数える
    pub fn record(&self, e: InputEvent) {
        if self.inner.closed.load(Ordering::Acquire) {
            return;
        }
        let mut q = lock(&self.inner.queue);
        if q.len() >= QUEUE_SIZE {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
        } else {
            q.push_back(e);
            if q.len() >= BATCH {
                self.inner.wake.notify_all();
            }
        }
    }

    /// 待ち行列のものを今すぐ書く
    pub fn flush(&self) {
        self.inner.flush();
    }

    /// 書くスレッドを止め（1 秒まで待つ）、残りを書く
    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        {
            let _q = lock(&self.inner.queue);
            self.inner.wake.notify_all();
        }
        if let Some(h) = lock(&self.thread).take() {
            let start = std::time::Instant::now();
            while !h.is_finished() && start.elapsed() < Duration::from_secs(1) {
                std::thread::sleep(Duration::from_millis(5));
            }
            if h.is_finished() {
                let _ = h.join();
            }
        }
        self.inner.flush();
    }

    /// 古い日と容量を超えた分を、古い日から消す。`today` のファイルは消さない
    pub fn prune(&self, today: Date) {
        self.inner.prune(today);
    }

    /// 全部消す（設定の画面から）。消したファイルの数
    pub fn clear_all(&self) -> usize {
        let mut cur = lock(&self.inner.io);
        lock(&self.inner.queue).clear();
        self.inner.dropped.store(0, Ordering::Relaxed);
        let files = self.inner.log_files();
        for f in &files {
            let _ = fs::remove_file(f);
        }
        *cur = None;
        files.len()
    }

    /// （ファイル数, 合計のバイト数）
    pub fn stats(&self) -> (usize, u64) {
        let f = self.inner.log_files();
        (f.len(), f.iter().map(|p| file_len(p)).sum())
    }

    /// 新しい日から、最後の `n` 行
    pub fn tail(&self, n: usize) -> Vec<String> {
        let mut files = self.inner.log_files();
        files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        let mut out: VecDeque<String> = VecDeque::new();
        for f in files {
            let text = fs::read(&f).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            for l in kotlin_lines(&text).into_iter().rev() {
                out.push_front(l);
                if out.len() >= n {
                    return out.into();
                }
            }
        }
        out.into()
    }
}

impl Drop for InputLogWriter {
    fn drop(&mut self) {
        // 閉じ忘れても書くスレッドは止める（待たない）
        self.inner.closed.store(true, Ordering::Release);
        let _q = lock(&self.inner.queue);
        self.inner.wake.notify_all();
    }
}

fn file_len(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Kotlin の `readLines`（`\n`・`\r`・`\r\n` で切る。最後の空行は出ない）
fn kotlin_lines(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

impl Inner {
    fn run(self: Arc<Self>) {
        while !self.closed.load(Ordering::Acquire) {
            {
                let q = lock(&self.queue);
                if q.len() < BATCH {
                    let _ = self.wake.wait_timeout(q, Duration::from_secs(2));
                }
            }
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            self.flush();
        }
    }

    fn day_of(&self, t: i64) -> Date {
        Timestamp::from_millisecond(t)
            .map(|ts| ts.to_zoned(self.zone.clone()).date())
            .unwrap_or_else(|_| Date::constant(1970, 1, 1))
    }

    fn flush(&self) {
        let mut cur = lock(&self.io);
        let mut batch: Vec<InputEvent> = lock(&self.queue).drain(..).collect();
        let lost = self.dropped.swap(0, Ordering::Relaxed);
        if lost > 0 {
            let t = batch.last().map(|e| e.t).unwrap_or_else(now_ms);
            batch.push(InputEvent { t, ev: "dropped", fields: vec![("n", LogValue::Int(lost as i64))] });
        }
        if batch.is_empty() {
            return;
        }
        // 日ごとにまとめて書く（最初に出てきた日の順）
        let mut groups: Vec<(Date, Vec<&InputEvent>)> = Vec::new();
        for e in &batch {
            let d = self.day_of(e.t);
            match groups.iter_mut().find(|(g, _)| *g == d) {
                Some((_, v)) => v.push(e),
                None => groups.push((d, vec![e])),
            }
        }
        for (day, events) in groups {
            let _ = self.append(&mut cur, day, &events);
        }
    }

    fn file_of(&self, day: Date) -> PathBuf {
        self.dir.join(format!("{day}.jsonl"))
    }

    fn append(&self, cur: &mut Option<Date>, day: Date, events: &[&InputEvent]) -> std::io::Result<()> {
        self.ensure_dir()?;
        if *cur != Some(day) {
            *cur = Some(day);
            self.prune(day);
        }
        let path = self.file_of(day);
        let existing = fs::metadata(&path).ok();
        if existing.as_ref().is_some_and(|m| m.len() > DAY_LIMIT) {
            return Ok(());
        }
        let is_new = existing.is_none();
        let mut text = String::new();
        if is_new {
            if let Some(h) = lock(&self.header).as_ref() {
                text.push_str(&encode_event(&h()));
                text.push('\n');
            }
        }
        for e in events {
            text.push_str(&encode_event(e));
            text.push('\n');
        }
        let mut f = open_append(&path)?;
        f.write_all(text.as_bytes())
    }

    fn ensure_dir(&self) -> std::io::Result<()> {
        if self.dir.is_dir() {
            return Ok(());
        }
        fs::create_dir_all(&self.dir)?;
        restrict(&self.dir, 0o700);
        Ok(())
    }

    fn prune(&self, today: Date) {
        let mut files = self.log_files();
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        let limit = today.checked_sub(SignedDuration::from_hours(24 * (self.keep_days)())).unwrap_or(today);
        for f in &files {
            if date_of(f).is_some_and(|d| d < limit) {
                let _ = fs::remove_file(f);
            }
        }
        let mut rest = self.log_files();
        rest.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        let mut total: u64 = rest.iter().map(|p| file_len(p)).sum();
        let cap = (self.max_bytes)();
        for f in rest {
            if total <= cap {
                break;
            }
            if date_of(&f) == Some(today) {
                continue;
            }
            total = total.saturating_sub(file_len(&f));
            let _ = fs::remove_file(&f);
        }
    }

    fn log_files(&self) -> Vec<PathBuf> {
        let Ok(rd) = fs::read_dir(&self.dir) else { return Vec::new() };
        rd.filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file() && date_of(p).is_some())
            .collect()
    }
}

fn date_of(p: &Path) -> Option<Date> {
    let name = p.file_name()?.to_str()?;
    name.strip_suffix(".jsonl")?.parse().ok()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(unix)]
fn open_append(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new().create(true).append(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
fn open_append(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(unix)]
fn restrict(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn restrict(_p: &Path, _mode: u32) {}
