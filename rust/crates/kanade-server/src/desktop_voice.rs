//! DesktopVoice のスレッド群（Kotlin の `DesktopVoice`。設計 docs/RUST-PHASE3B-DESIGN.md 6 章 V1〜V10）。
//!
//! スレッド（どれも host を `Weak<dyn VoiceSink>` で持つ。輪にしない）:
//! - 録音: [`AudioInput`] を持ち、開く・塊を読む・閉じる。**host を呼ばない**（V6）。記録は engine.log へ直に
//! - 送り: 回の輪から 1600 標本ずつ汲み、ためた音へ追記してから `voice_event(Audio)`（V8）。止めたら端数まで汲んで認識へ渡す
//! - 認識の作業 1 本: 確定のモデル（`Mutex<Slots>`）を持ち、読み込み・差し替え・使わない時間が続いた後の解放もここ（V7）。答えは必ず 1 回（V4）
//! - 途中の文字: ReazonSpeech を持つ。600ms ごとに後ろ 30 秒を文字にする
//! - 予約: 長押しの合図（[`Scheduler`] の本物）
//!
//! 錠の順: host の錠 → 回の錠（`state`・`buf`）／`current`／設定／予約の表。逆向きは作らない（どれも host の錠を持ったまま取らない）。
//! モデルの錠（`slots`）は host の錠の中で取らない

use crate::voice::{FinalRecognizer, Log};
use kanade_voice::catalog::{Kind, VoiceFinal};
use kanade_voice::session::{Scheduler, VoiceEvent, VoiceService, SAMPLE_RATE};
use kanade_voice::spoken::SpokenPunctuation;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 送る塊の大きさ（約 100ms。Kotlin は 3200 バイト＝1600 標本ずつ読む）
pub const CHUNK: usize = 1600;
/// 録れる長さの上限（2 分。超えた分は捨てる＝頭の 2 分を残す。Kotlin の `MAX_BYTES`）
pub const MAX_SAMPLES: usize = SAMPLE_RATE as usize * 120;
/// 途中の文字を作る間隔（Android 版と同じ）
pub const PARTIAL_INTERVAL: Duration = Duration::from_millis(600);
/// 途中の文字は後ろの何標本だけで作るか（30 秒）
pub const PARTIAL_MAX_SAMPLES: usize = SAMPLE_RATE as usize * 30;
/// 録音を始めるとき、マイクが開くのを host の錠の中で待つ上限（F2 の問 2）
pub const OPEN_WAIT: Duration = Duration::from_secs(1);
/// 確定のモデルを使わなくなってから放すまでの既定（秒）。60 秒: 読み直しは whisper-small で約 0.3 秒・kotoba で約 0.9 秒
/// （ページが温かいとき）で、録音を始めたときの先読み（`Job::Preload`）が話している間に済ませるので、短くしても待たされにくい。
/// 放すと常駐が small で約 190MB・kotoba で約 540MB 減る。`KANADE_VOICE_UNLOAD_SECONDS` で替えられる（0 なら放さない）
pub const UNLOAD_AFTER_SECONDS: u64 = 60;
/// 裏のスレッドが閉じた印を見る間隔
const POLL: Duration = Duration::from_millis(50);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 裏のスレッドから host へ出来事を入れる口（`Host::voice_event`）
pub trait VoiceSink: Send + Sync {
    fn voice_event(&self, ev: VoiceEvent);
}

impl VoiceSink for kanade_host::Host {
    fn voice_event(&self, ev: VoiceEvent) {
        kanade_host::Host::voice_event(self, ev);
    }
}

/// 確定のモデルの置き場（[`crate::voice::Models`] の口。試験は偽物を入れる）。認識の作業のスレッドだけが読み込み・放す
pub trait Slots: Send {
    /// 選んだもの（無ければ既定）を読んで返す
    fn get(&mut self, english: bool, chosen: VoiceFinal) -> Option<&mut dyn FinalRecognizer>;
    /// 読んであれば返す（読まない）。読んだモデルも返す
    fn loaded(&mut self, english: bool) -> Option<(VoiceFinal, &mut dyn FinalRecognizer)>;
    fn unload(&mut self);
    fn is_loaded(&self) -> bool;
    /// 記録に出す、最後に読んだモデル
    fn last_model(&self) -> Option<VoiceFinal>;
}

/// 途中の文字のモデル（ReazonSpeech）。途中の文字のスレッドだけが持つ
pub trait PartialRecognizer: Send {
    fn is_ready(&self) -> bool;
    fn recognize(&mut self, pcm: &[f32]) -> Option<String>;
}

/// 読んだ結果
pub enum Read {
    /// 16kHz・モノラルの音
    Chunk(Vec<f32>),
    /// まだ無い（呼ぶ側は閉じろの指示を見てまた読む）
    Idle,
    /// 機器が消えた・読めない
    Gone(String),
}

/// 開いた録音（録音のスレッドの上だけで使う。`Send` でなくてよい＝cpal の Stream を持てる）
pub trait AudioSource {
    /// 次の塊を読む。長くても 100ms ほどで戻ること（閉じろの指示を見るため）
    fn read(&mut self) -> Read;
}

/// マイク（の代わり）。録音のスレッドへ移して使う。開くのは待つことがあり、失敗しうる。閉じるのは Drop
pub trait AudioInput: Send {
    fn open(&mut self) -> Result<Box<dyn AudioSource>, String>;
}

/// 開けない口（`audio` を付けずに組んだ版。F12 を取る動きと「マイクを使えません」の表示は Kotlin と同じになる）
pub struct NoMic;

impl AudioInput for NoMic {
    fn open(&mut self) -> Result<Box<dyn AudioSource>, String> {
        Err("マイクが無い（録音を付けずに組んだ版）".into())
    }
}

/// 試験用: wav（16kHz・モノラル・16bit）をマイクの代わりに流す（`KANADE_VOICE_STREAM_WAV`。Kotlin の `StreamedWav`）。
/// ふつうは実時間で流し、終わったら無音を返し続ける。`fast` なら待たずに流し、終わりの後に無音を `tail` 標本だけ足して止まる
pub struct WavInput {
    path: PathBuf,
    fast: bool,
    tail: usize,
    /// 流し終えたら立つ（`fast` のときの確かめ用）
    pub drained: Arc<AtomicBool>,
}

impl WavInput {
    pub fn new(path: PathBuf, fast: bool) -> WavInput {
        WavInput { path, fast, tail: SAMPLE_RATE as usize * 2, drained: Arc::new(AtomicBool::new(false)) }
    }
}

/// 16kHz・モノラル・16bit の wav の音（44 バイトの見出しの後。Kotlin の読み方と同じ）
pub fn read_wav_samples(bytes: &[u8]) -> Vec<f32> {
    bytes.get(44..).unwrap_or(&[]).as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}

struct WavSource {
    data: Vec<f32>,
    at: usize,
    started: Instant,
    fast: bool,
    end: usize,
    drained: Arc<AtomicBool>,
}

impl AudioSource for WavSource {
    fn read(&mut self) -> Read {
        if self.fast && self.at >= self.end {
            self.drained.store(true, Ordering::SeqCst);
            std::thread::sleep(POLL);
            return Read::Idle;
        }
        if !self.fast {
            // 実時間に合わせる
            let due = self.started + Duration::from_micros((self.at + CHUNK) as u64 * 1_000_000 / SAMPLE_RATE as u64);
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
        }
        let chunk: Vec<f32> = (self.at..self.at + CHUNK).map(|i| self.data.get(i).copied().unwrap_or(0.0)).collect();
        self.at += CHUNK;
        Read::Chunk(chunk)
    }
}

impl AudioInput for WavInput {
    fn open(&mut self) -> Result<Box<dyn AudioSource>, String> {
        let bytes = std::fs::read(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        let data = read_wav_samples(&bytes);
        let end = data.len() + self.tail;
        self.drained.store(false, Ordering::SeqCst);
        Ok(Box::new(WavSource { data, at: 0, started: Instant::now(), fast: self.fast, end, drained: self.drained.clone() }))
    }
}

/// 回の状態（V5。開くのを待つ時間切れと、録音のスレッドが開けたのを CAS で競る）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Opening,
    Opened,
    Failed,
    Abandoned,
}

#[derive(Default)]
struct RecBuf {
    /// 録音のスレッドが積み、送りのスレッドが汲む
    ring: VecDeque<f32>,
    /// 録音のスレッドがこの回を閉じた（以後 ring は増えない）
    ended: bool,
    /// ためた音（送りのスレッドだけが足す。`trim` は host の錠の中で削る）
    samples: Vec<f32>,
    /// 最後の途中の文字（話した記号に直す前。確定の文が作れなかったときに使う）
    last_partial: Option<String>,
}

/// 録音の 1 回（V8）
struct Rec {
    /// 回の番号。録音中に次の start が来たら、前の回を続けて番号だけ付け替える
    id: AtomicU32,
    /// 録音の途中で機器が消えた（録音のスレッドが立てて `end` する）
    lost: AtomicBool,
    english: bool,
    open: Mutex<Open>,
    open_cv: Condvar,
    buf: Mutex<RecBuf>,
    buf_cv: Condvar,
}

impl Rec {
    fn new(id: u32, english: bool) -> Arc<Rec> {
        Arc::new(Rec { id: AtomicU32::new(id), lost: AtomicBool::new(false), english, open: Mutex::new(Open::Opening), open_cv: Condvar::new(), buf: Mutex::new(RecBuf::default()), buf_cv: Condvar::new() })
    }

    fn id(&self) -> u32 {
        self.id.load(Ordering::SeqCst)
    }

    fn ended(&self) -> bool {
        lock(&self.buf).ended
    }

    /// `Opening` のときだけ `to` にする。替えられたら true
    fn settle(&self, to: Open) -> bool {
        let mut g = lock(&self.open);
        if *g != Open::Opening {
            return false;
        }
        *g = to;
        self.open_cv.notify_all();
        true
    }

    fn end(&self) {
        lock(&self.buf).ended = true;
        self.buf_cv.notify_all();
    }

    /// 後ろの `n` 標本
    fn tail(&self, n: usize) -> Vec<f32> {
        let b = lock(&self.buf);
        b.samples[b.samples.len().saturating_sub(n)..].to_vec()
    }
}

/// 設定（取っ手から替える。次の回・次の仕事から効く）
#[derive(Clone)]
pub struct VoiceConfig {
    pub final_model: VoiceFinal,
    pub final_model_en: VoiceFinal,
    /// 話した句読点（「まる」→「。」）を直す
    pub spoken_punctuation: bool,
    /// 使わなくなってからモデルを放すまで（`None` なら放さない）
    pub unload_after: Option<Duration>,
}

fn unload_after_from_env() -> Option<Duration> {
    let s = std::env::var("KANADE_VOICE_UNLOAD_SECONDS").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(UNLOAD_AFTER_SECONDS);
    (s > 0).then(|| Duration::from_secs(s))
}

impl Default for VoiceConfig {
    fn default() -> Self {
        VoiceConfig { final_model: VoiceFinal::default_model(), final_model_en: VoiceFinal::default_english(), spoken_punctuation: true, unload_after: unload_after_from_env() }
    }
}

enum RecCmd {
    Open(Arc<Rec>),
    Close(u32),
    Wake,
}

enum SendCmd {
    Begin(Arc<Rec>),
    /// 止めた: 端数まで汲み、`deliver` なら認識へ渡す
    Finish { id: u32, deliver: bool },
    Wake,
}

enum Job {
    Preload(bool),
    Hold { rec: u32, pcm: Vec<f32>, english: bool, fallback: Option<String> },
    Segment { seq: u32, pcm: Vec<f32>, english: bool },
    /// 何もせず答えだけ返す（録音していないときの stop。その場で返すと錠の再入になる。V4）
    Answer(VoiceEvent),
    /// 最後の仕事の時刻を今にする（録音を閉じたとき。Kotlin の `scheduleUnload`）
    Touch,
    Wake,
}

enum PartialCmd {
    Begin(Arc<Rec>),
    Wake,
}

struct Shared {
    log: Log,
    sink: Weak<dyn VoiceSink>,
    closed: AtomicBool,
    /// 録音している回（0 は録音なし。`start` が成功したら入れ、`stop`・`cancel`・`halt` で 0。V5 の保険）
    active_rec: AtomicU32,
    /// 録音中の start で回の番号を付け替えるとき（`Rec::id` と `active_rec` の 2 つ）を、見る側と取り合う錠。
    /// 見る側は食い違いを見たときだけこの錠の中で見直す（付け替えの途中を「別の回」と取り違えない）
    renumber: Mutex<()>,
    /// 録音のスレッドが `open` の中にいる（前の回が返っていない間の `start` は待たずに false）
    in_open: AtomicBool,
    config: RwLock<VoiceConfig>,
    /// 確定のモデル（モデルの錠。host の錠の中で取らない）
    slots: Mutex<Box<dyn Slots>>,
    /// 途中の文字を英語で出せるか（確定の英語のモデルが whisper でなく、入っているか）の判定に使う置き場
    data: PathBuf,
    /// 積んだまま答えていない仕事（認識・答え）の数と、送りのスレッドが汲み終えていない回の数（CLI の待ち合わせ用）
    pending: AtomicUsize,
    /// 録音のスレッドが積んで、送りのスレッドがまだ届け終えていない標本の数
    backlog: AtomicUsize,
    /// 試験用: 長押しの音の代わりにこの wav を使う（`KANADE_VOICE_WAV`）
    hold_wav: Option<PathBuf>,
}

impl Shared {
    /// この回が今録音している回か（付け替えの途中なら終わるのを待って見直す）
    fn is_active(&self, rec: &Rec) -> bool {
        if self.active_rec.load(Ordering::SeqCst) == rec.id() {
            return true;
        }
        let _g = lock(&self.renumber);
        self.active_rec.load(Ordering::SeqCst) == rec.id()
    }

    fn deliver(&self, ev: VoiceEvent) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        if let Some(s) = self.sink.upgrade() {
            // host の中の panic で、送り・認識の作業のスレッドを死なせない（Kotlin の Executor は次の仕事を続ける）
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.voice_event(ev))).is_err() {
                eprintln!("[kanade] 音声の出来事の処理が panic した（この出来事は捨てた）");
            }
        }
    }

    fn config(&self) -> VoiceConfig {
        self.config.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn spoken(&self, text: String, english: bool) -> String {
        if self.config().spoken_punctuation && !english {
            SpokenPunctuation::default_table().apply(&text, true)
        } else {
            text
        }
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

/// 作るのに要るもの
pub struct VoiceParts {
    pub input: Box<dyn AudioInput>,
    pub slots: Box<dyn Slots>,
    pub partial: Box<dyn PartialRecognizer>,
    pub log: Log,
    /// モデルの置き場（英語の途中の文字を出せるかを見る）
    pub data: PathBuf,
    pub config: VoiceConfig,
    /// 試験用: 長押しの音の代わりにこの wav を使う（`KANADE_VOICE_WAV`）
    pub hold_wav: Option<PathBuf>,
}

/// [`DesktopVoice::start`] が返すもの（取っ手と、host に渡す VoiceService・Scheduler）
pub type Started = (DesktopVoice, Box<dyn VoiceService>, Box<dyn Scheduler>);

/// DesktopVoice の取っ手（kanade-server が持つ）。VoiceService と Scheduler は [`DesktopVoice::start`] が返し、host に渡す
pub struct DesktopVoice {
    sh: Arc<Shared>,
    sched: Arc<SchedShared>,
    rec_tx: Sender<RecCmd>,
    send_tx: Sender<SendCmd>,
    job_tx: Sender<Job>,
    partial_tx: Sender<PartialCmd>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl DesktopVoice {
    /// スレッドを起こす。返す VoiceService・Scheduler は `Host::set_voice` に 1 回だけ渡す（V9）
    pub fn start(sink: Weak<dyn VoiceSink>, parts: VoiceParts) -> std::io::Result<Started> {
        let VoiceParts { input, slots, partial, log, data, config, hold_wav } = parts;
        let sh = Arc::new(Shared {
            log,
            sink,
            closed: AtomicBool::new(false),
            active_rec: AtomicU32::new(0),
            renumber: Mutex::new(()),
            in_open: AtomicBool::new(false),
            config: RwLock::new(config),
            slots: Mutex::new(slots),
            data,
            pending: AtomicUsize::new(0),
            backlog: AtomicUsize::new(0),
            hold_wav,
        });
        let sched = Arc::new(SchedShared { table: Mutex::new(SchedTable::default()), cv: Condvar::new(), closed: AtomicBool::new(false) });
        let (rec_tx, rec_rx) = channel();
        let (send_tx, send_rx) = channel();
        let (job_tx, job_rx) = channel();
        let (partial_tx, partial_rx) = channel();
        let mut threads = Vec::new();
        let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| std::thread::Builder::new().name(name.into()).spawn(f);
        {
            let sh = sh.clone();
            threads.push(spawn("voice-record", Box::new(move || record_loop(&sh, input, rec_rx)))?);
        }
        {
            let (sh, rec_tx, job_tx) = (sh.clone(), rec_tx.clone(), job_tx.clone());
            threads.push(spawn("voice-send", Box::new(move || send_loop(&sh, send_rx, rec_tx, job_tx)))?);
        }
        {
            let sh = sh.clone();
            threads.push(spawn("voice-recognize", Box::new(move || work_loop(&sh, job_rx)))?);
        }
        {
            let sh = sh.clone();
            threads.push(spawn("voice-partial", Box::new(move || partial_loop(&sh, partial, partial_rx)))?);
        }
        {
            let (sched, sh) = (sched.clone(), sh.clone());
            threads.push(spawn("voice-timer", Box::new(move || timer_loop(&sched, &sh)))?);
        }
        let service = Box::new(DesktopService {
            sh: sh.clone(),
            rec_tx: rec_tx.clone(),
            send_tx: send_tx.clone(),
            job_tx: job_tx.clone(),
            partial_tx: partial_tx.clone(),
            current: None,
        });
        let scheduler = Box::new(DesktopScheduler { sh: sched.clone() });
        let me = DesktopVoice { sh, sched, rec_tx, send_tx, job_tx, partial_tx, threads: Mutex::new(threads) };
        Ok((me, service, scheduler))
    }

    /// 設定を替える（次の回・次の仕事から効く。モデルを替えたら次に使うときに読み直す）
    pub fn set_config(&self, f: impl FnOnce(&mut VoiceConfig)) {
        f(&mut self.sh.config.write().unwrap_or_else(|e| e.into_inner()));
    }

    pub fn config(&self) -> VoiceConfig {
        self.sh.config()
    }

    /// 積んだまま答えていない仕事と、汲み終えていない回の数（0 なら裏で動いているものは無い。`voice --listen --fast` の待ち合わせ）
    pub fn pending(&self) -> usize {
        self.sh.pending.load(Ordering::SeqCst)
    }

    /// 録った音のうち、まだ host へ届け終えていない標本の数
    pub fn backlog(&self) -> usize {
        self.sh.backlog.load(Ordering::SeqCst)
    }

    /// 録音のスレッドがマイクを開いている途中か
    pub fn opening(&self) -> bool {
        self.sh.in_open.load(Ordering::SeqCst)
    }

    /// 録音している回（0 は録音なし）
    pub fn active_rec(&self) -> u32 {
        self.sh.active_rec.load(Ordering::SeqCst)
    }

    /// 閉じる（V9）。`Host::close` の後に呼ぶ。録音を止め、各スレッドへ閉じた印を出して `deadline` まで待つ。
    /// 時間切れなら放置する（使っているモデルを別のスレッドから放さない）。全部終われば true。この後は host へ何も届けない
    pub fn close(&self, deadline: Instant) -> bool {
        self.wake_all();
        let threads = std::mem::take(&mut *lock(&self.threads));
        while threads.iter().any(|t| !t.is_finished()) {
            if Instant::now() >= deadline {
                (self.sh.log)("音声のスレッドが時間内に終わらない（放置する）");
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        for t in threads {
            let _ = t.join();
        }
        true
    }

    fn wake_all(&self) {
        self.sh.closed.store(true, Ordering::SeqCst);
        self.sh.active_rec.store(0, Ordering::SeqCst);
        let _ = self.rec_tx.send(RecCmd::Wake);
        let _ = self.send_tx.send(SendCmd::Wake);
        let _ = self.job_tx.send(Job::Wake);
        let _ = self.partial_tx.send(PartialCmd::Wake);
        self.sched.close();
    }
}

impl Drop for DesktopVoice {
    /// 印と知らせだけ（待たない）
    fn drop(&mut self) {
        self.wake_all();
    }
}

// ---- VoiceService（host の錠の中で呼ばれる。待つのは start の最大 1 秒だけ。host を呼び返さない。V1） ----

struct DesktopService {
    sh: Arc<Shared>,
    rec_tx: Sender<RecCmd>,
    send_tx: Sender<SendCmd>,
    job_tx: Sender<Job>,
    partial_tx: Sender<PartialCmd>,
    /// 録音している回
    current: Option<Arc<Rec>>,
}

impl DesktopService {
    fn queue(&self, job: Job) {
        let counted = matches!(job, Job::Hold { .. } | Job::Segment { .. } | Job::Answer(_));
        if counted {
            self.sh.pending.fetch_add(1, Ordering::SeqCst);
        }
        if self.job_tx.send(job).is_err() && counted {
            self.sh.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// 録音を閉じる。`deliver` なら止めた音を認識へ渡す（送りのスレッドが端数まで汲んでから）
    fn close_current(&mut self, deliver: bool) -> bool {
        let Some(rec) = self.current.take() else { return false };
        self.sh.active_rec.store(0, Ordering::SeqCst);
        let _ = self.rec_tx.send(RecCmd::Close(rec.id()));
        let _ = self.send_tx.send(SendCmd::Finish { id: rec.id(), deliver });
        true
    }
}

impl VoiceService for DesktopService {
    fn start(&mut self, english: bool, rec: u32) -> bool {
        if self.sh.closed() {
            return false;
        }
        // Kotlin と同じく、録音中の start は前の回を続ける（英語かどうかも前のまま）。回の番号だけ付け替える（session は録音中に呼ばない）
        if let Some(r) = self.current.clone().filter(|r| !r.ended()) {
            {
                let _g = lock(&self.sh.renumber);
                r.id.store(rec, Ordering::SeqCst);
                self.sh.active_rec.store(rec, Ordering::SeqCst);
            }
            (self.sh.log)("録音中に次の録音を始めた（前の回を続ける）");
            return true;
        }
        // 機器が消えて終わっている回が残っていれば片付ける
        self.close_current(false);
        if self.sh.in_open.load(Ordering::SeqCst) {
            (self.sh.log)("前の回のマイクがまだ開いている途中");
            return false;
        }
        let r = Rec::new(rec, english);
        // 送りのスレッドの保険（active_rec と違う回の塊は閉じさせる）に引っかからないよう、開く前に入れる。失敗したら 0 に戻す
        self.sh.active_rec.store(rec, Ordering::SeqCst);
        if self.rec_tx.send(RecCmd::Open(r.clone())).is_err() {
            self.sh.active_rec.store(0, Ordering::SeqCst);
            return false;
        }
        let state = {
            let g = lock(&r.open);
            let (mut g, _) = r.open_cv.wait_timeout_while(g, OPEN_WAIT, |s| *s == Open::Opening).unwrap_or_else(|e| e.into_inner());
            if *g == Open::Opening {
                *g = Open::Abandoned;
            }
            *g
        };
        if state != Open::Opened {
            self.sh.active_rec.store(0, Ordering::SeqCst);
            if state == Open::Abandoned {
                (self.sh.log)("マイクが 1 秒で開かない（あきらめた）");
            }
            return false;
        }
        self.current = Some(r.clone());
        self.sh.pending.fetch_add(1, Ordering::SeqCst);
        if self.send_tx.send(SendCmd::Begin(r.clone())).is_err() {
            self.sh.pending.fetch_sub(1, Ordering::SeqCst);
        }
        // 録っているあいだにモデルを読んでおく（離してから待たせない）
        self.queue(Job::Preload(english));
        // 話している途中の文字: 日本語は ReazonSpeech。英語は確定に使う英語のモデル（whisper は遅いので出さない）
        let _ = self.partial_tx.send(PartialCmd::Begin(r));
        true
    }

    fn stop(&mut self, rec: u32) {
        if self.current.as_ref().is_some_and(|r| r.id() == rec) {
            self.close_current(true);
        } else {
            // 録っていない（開けなかった・もう閉じた）: 答えは必ず 1 回、別のスレッドから（V4）
            self.queue(Job::Answer(VoiceEvent::HoldText { rec, text: None }));
        }
    }

    fn cancel(&mut self) {
        if self.close_current(false) {
            (self.sh.log)("録音を取り消した");
            self.queue(Job::Touch);
        }
    }

    fn halt(&mut self) {
        if self.close_current(false) {
            (self.sh.log)("聞き続けるモードを終えた");
            self.queue(Job::Touch);
        }
    }

    fn trim(&mut self, keep: usize) {
        let Some(r) = &self.current else { return };
        let mut b = lock(&r.buf);
        let n = b.samples.len();
        if keep < n {
            b.samples.drain(..n - keep);
        }
    }

    fn recognize(&mut self, seq: u32, pcm: Vec<f32>, english: bool) {
        self.queue(Job::Segment { seq, pcm, english });
    }

    fn model_name(&self, english: bool) -> String {
        let c = self.sh.config();
        (if english { c.final_model_en } else { c.final_model }).id.to_string()
    }
}

impl Drop for DesktopService {
    /// 印と知らせだけ（join しない。最後の `Arc<Host>` が裏のスレッドの上で落ちうる。V9）
    fn drop(&mut self) {
        self.sh.closed.store(true, Ordering::SeqCst);
        self.sh.active_rec.store(0, Ordering::SeqCst);
        let _ = self.rec_tx.send(RecCmd::Wake);
        let _ = self.send_tx.send(SendCmd::Wake);
        let _ = self.job_tx.send(Job::Wake);
        let _ = self.partial_tx.send(PartialCmd::Wake);
    }
}

// ---- 録音のスレッド（host を呼ばない。V6） ----

fn record_loop(sh: &Shared, mut input: Box<dyn AudioInput>, rx: Receiver<RecCmd>) {
    let mut cur: Option<(Arc<Rec>, Box<dyn AudioSource>)> = None;
    let close = |cur: &mut Option<(Arc<Rec>, Box<dyn AudioSource>)>| {
        if let Some((rec, src)) = cur.take() {
            drop(src);
            rec.end();
        }
    };
    loop {
        if sh.closed() {
            close(&mut cur);
            return;
        }
        let cmd = if cur.is_some() {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(_) => {
                    close(&mut cur);
                    return;
                }
            }
        } else {
            match rx.recv_timeout(POLL) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        };
        match cmd {
            Some(RecCmd::Open(rec)) => {
                // 前の回の Stream を落とす時間も、次の 1 秒に入る
                close(&mut cur);
                sh.in_open.store(true, Ordering::SeqCst);
                let opened = catch_unwind(AssertUnwindSafe(|| input.open())).unwrap_or_else(|_| Err("開く途中で落ちた".into()));
                sh.in_open.store(false, Ordering::SeqCst);
                match opened {
                    Ok(src) => {
                        if rec.settle(Open::Opened) {
                            cur = Some((rec, src));
                        } else {
                            // host が待ちきれずにあきらめた回: その場で閉じる（V5）
                            drop(src);
                            rec.end();
                            (sh.log)("マイクが開いたのが遅かったので閉じた");
                        }
                    }
                    Err(e) => {
                        (sh.log)(&format!("マイクを開けない: {e}"));
                        rec.settle(Open::Failed);
                        rec.end();
                    }
                }
            }
            Some(RecCmd::Close(id)) => {
                if cur.as_ref().is_some_and(|(r, _)| r.id() == id) {
                    close(&mut cur);
                }
            }
            Some(RecCmd::Wake) | None => {}
        }
        let Some((rec, src)) = cur.as_mut() else { continue };
        match catch_unwind(AssertUnwindSafe(|| src.read())) {
            Ok(Read::Chunk(c)) => {
                if !c.is_empty() {
                    sh.backlog.fetch_add(c.len(), Ordering::SeqCst);
                    lock(&rec.buf).ring.extend(c);
                    rec.buf_cv.notify_all();
                }
            }
            Ok(Read::Idle) => {}
            Ok(Read::Gone(e)) => {
                // 録音の途中で機器が消えた: 記録して閉じ、送りのスレッドに host へ知らせさせる（ここでは host を呼ばない。V6）
                (sh.log)(&format!("録音の機器が消えた: {e}"));
                rec.lost.store(true, Ordering::SeqCst);
                close(&mut cur);
            }
            Err(_) => {
                // 機器が消えたのと同じ扱い（送りのスレッドが host に知らせて片付ける。立てないと送りのスレッドが空回りする）
                (sh.log)("録音の読み込みで落ちた");
                rec.lost.store(true, Ordering::SeqCst);
                close(&mut cur);
            }
        }
    }
}

// ---- 送りのスレッド（V8） ----

fn send_loop(sh: &Shared, rx: Receiver<SendCmd>, rec_tx: Sender<RecCmd>, job_tx: Sender<Job>) {
    let mut waiting: VecDeque<Arc<Rec>> = VecDeque::new();
    // 回を始める前に届いた Finish（ふつうは無い）
    let mut finished: HashMap<u32, bool> = HashMap::new();
    // 機器が消えて片付けた回（後から届く Finish を受けるため）。Finish が来たら消す
    let mut lost: VecDeque<u32> = VecDeque::new();
    // Finish を受ける。機器が消えて片付けた回あてなら、止めた（deliver）ときだけ空の答えを返す（答えは必ず 1 回。V4）
    let on_finish = |finished: &mut HashMap<u32, bool>, lost: &mut VecDeque<u32>, id: u32, deliver: bool| {
        if let Some(i) = lost.iter().position(|&l| l == id) {
            lost.remove(i);
            if deliver {
                sh.pending.fetch_add(1, Ordering::SeqCst);
                if job_tx.send(Job::Answer(VoiceEvent::HoldText { rec: id, text: None })).is_err() {
                    sh.pending.fetch_sub(1, Ordering::SeqCst);
                }
            }
        } else {
            finished.insert(id, deliver);
        }
    };
    loop {
        if sh.closed() {
            return;
        }
        let rec = match waiting.pop_front() {
            Some(r) => r,
            None => match rx.recv_timeout(POLL) {
                Ok(SendCmd::Begin(r)) => r,
                Ok(SendCmd::Finish { id, deliver }) => {
                    on_finish(&mut finished, &mut lost, id, deliver);
                    continue;
                }
                Ok(SendCmd::Wake) | Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return,
            },
        };
        let mut finish = finished.remove(&rec.id());
        let mut finish_at: Option<Instant> = finish.map(|_| Instant::now());
        let mut told_close = false;
        loop {
            if sh.closed() {
                return;
            }
            // 指示を見る
            loop {
                match rx.try_recv() {
                    Ok(SendCmd::Begin(r)) => waiting.push_back(r),
                    Ok(SendCmd::Finish { id, deliver }) if id == rec.id() => {
                        finish = Some(deliver);
                        finish_at = Some(Instant::now());
                    }
                    Ok(SendCmd::Finish { id, deliver }) => {
                        on_finish(&mut finished, &mut lost, id, deliver);
                    }
                    Ok(SendCmd::Wake) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => return,
                }
            }
            // 塊を汲んでためた音へ足す（追記 → Audio の順）
            let (chunks, ended) = {
                let b = lock(&rec.buf);
                let (mut b, _) = rec
                    .buf_cv
                    .wait_timeout_while(b, POLL, |b| b.ring.len() < CHUNK && !b.ended)
                    .unwrap_or_else(|e| e.into_inner());
                let mut chunks = Vec::new();
                while b.ring.len() >= CHUNK {
                    chunks.push(b.ring.drain(..CHUNK).collect::<Vec<f32>>());
                }
                (chunks, b.ended)
            };
            let sent = chunks.len() * CHUNK;
            for chunk in chunks {
                // 1 塊足すごとに届ける: まとめて足すと、届けた先の trim が後の塊の分だけずれて頭が欠ける
                {
                    let mut b = lock(&rec.buf);
                    if b.samples.len() < MAX_SAMPLES {
                        b.samples.extend_from_slice(&chunk);
                    }
                }
                if finish.is_some() {
                    continue;
                }
                if !sh.is_active(&rec) {
                    // 保険: もう録音していない回の塊は送らず、録音のスレッドに閉じさせる（V5）
                    if !told_close {
                        let _ = rec_tx.send(RecCmd::Close(rec.id()));
                        told_close = true;
                    }
                    continue;
                }
                sh.deliver(VoiceEvent::Audio { rec: rec.id(), chunk });
            }
            sh.backlog.fetch_sub(sent, Ordering::SeqCst);
            if ended && finish.is_none() && rec.lost.load(Ordering::SeqCst) {
                // 機器が消えて録音が閉じた: host に知らせて（表示を録音していない状態に戻させる）、この回を片付ける
                {
                    let mut b = lock(&rec.buf);
                    let rest = b.ring.len();
                    b.ring.clear();
                    sh.backlog.fetch_sub(rest, Ordering::SeqCst);
                }
                let _ = sh.active_rec.compare_exchange(rec.id(), 0, Ordering::SeqCst, Ordering::SeqCst);
                sh.deliver(VoiceEvent::Lost { rec: rec.id() });
                // 片付けた回: 後から届く Finish（離した・次の start・halt）を受ける。届かないまま溜まらないよう古いものから捨てる
                lost.push_back(rec.id());
                if lost.len() > 16 {
                    lost.pop_front();
                }
                sh.pending.fetch_sub(1, Ordering::SeqCst);
                break;
            }
            let Some(deliver) = finish else { continue };
            // 止めた: 録音のスレッドが閉じるのを待って端数まで汲む（閉じないまま 2 秒たてば今ある分で進む）
            let late = finish_at.is_some_and(|t| t.elapsed() > Duration::from_secs(2));
            if !ended && !late {
                continue;
            }
            let (pcm, fallback) = {
                let mut b = lock(&rec.buf);
                let rest: Vec<f32> = b.ring.drain(..).collect();
                sh.backlog.fetch_sub(rest.len(), Ordering::SeqCst);
                if b.samples.len() < MAX_SAMPLES {
                    b.samples.extend_from_slice(&rest);
                }
                (std::mem::take(&mut b.samples), b.last_partial.take())
            };
            if deliver {
                sh.pending.fetch_add(1, Ordering::SeqCst);
                if job_tx.send(Job::Hold { rec: rec.id(), pcm, english: rec.english, fallback }).is_err() {
                    sh.pending.fetch_sub(1, Ordering::SeqCst);
                }
            }
            sh.pending.fetch_sub(1, Ordering::SeqCst);
            break;
        }
    }
}

// ---- 認識の作業のスレッド（V4・V7） ----

/// 仕事の答えを必ず 1 回届ける（抜けるときに届けていなければ `None` を届ける。panic でも）
struct Answer<'a> {
    sh: &'a Shared,
    ev: Option<VoiceEvent>,
}

impl Answer<'_> {
    fn send(mut self, text: Option<String>) {
        if let Some(mut ev) = self.ev.take() {
            match &mut ev {
                VoiceEvent::HoldText { text: t, .. } | VoiceEvent::Segment { text: t, .. } => *t = text,
                _ => {}
            }
            self.sh.deliver(ev);
            self.sh.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Answer<'_> {
    fn drop(&mut self) {
        if let Some(ev) = self.ev.take() {
            self.sh.deliver(ev);
            self.sh.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn work_loop(sh: &Shared, rx: Receiver<Job>) {
    let mut last_job = Instant::now();
    loop {
        if sh.closed() {
            return;
        }
        let job = match rx.recv_timeout(POLL * 4) {
            Ok(j) => j,
            Err(RecvTimeoutError::Timeout) => {
                // 使わない時間が続き（既定 60 秒）、録音も積んだ仕事も無ければ放す（V7。Kotlin は録音中にも放しうる。写さない）
                if sh.config().unload_after.is_some_and(|d| last_job.elapsed() >= d) && sh.active_rec.load(Ordering::SeqCst) == 0
                    // 止めてから Hold を積むまでの間（送りのスレッドが端数を汲んでいる間）も放さない
                    && sh.pending.load(Ordering::SeqCst) == 0
                {
                    let mut s = lock(&sh.slots);
                    if s.is_loaded() {
                        s.unload();
                        (sh.log)("音声のモデルを放した（使わない時間が続いた）");
                    }
                }
                continue;
            }
            Err(_) => return,
        };
        if sh.closed() {
            // 閉じた後は答えない（Answer を作らないまま捨てる。pending は数えたまま）
            return;
        }
        match job {
            Job::Wake => continue,
            Job::Touch => {}
            Job::Preload(english) => {
                let chosen = chosen_model(sh, english);
                let mut s = lock(&sh.slots);
                let _ = catch_unwind(AssertUnwindSafe(|| s.get(english, chosen).is_some()));
            }
            Job::Answer(ev) => Answer { sh, ev: Some(ev) }.send(None),
            Job::Hold { rec, pcm, english, fallback } => {
                let answer = Answer { sh, ev: Some(VoiceEvent::HoldText { rec, text: None }) };
                let pcm = match &sh.hold_wav {
                    Some(w) => std::fs::read(w).map(|b| read_wav_samples(&b)).unwrap_or(pcm),
                    None => pcm,
                };
                let text = transcribe(sh, english, &pcm, "");
                // 確定の文が作れなければ、話している途中に出していた文を使う（Android 版と同じ）
                answer.send(text.or(fallback).map(|t| sh.spoken(t, english)));
            }
            Job::Segment { seq, pcm, english } => {
                let answer = Answer { sh, ev: Some(VoiceEvent::Segment { seq, text: None }) };
                let text = transcribe(sh, english, &pcm, "区切り ");
                answer.send(text.map(|t| sh.spoken(t, english)));
            }
        }
        last_job = Instant::now();
    }
}

fn chosen_model(sh: &Shared, english: bool) -> VoiceFinal {
    let c = sh.config();
    if english {
        c.final_model_en
    } else {
        c.final_model
    }
}

/// モデルの錠の中で文字にする（落ちても None）。届けるのは錠を放してから（呼ぶ側）
fn transcribe(sh: &Shared, english: bool, pcm: &[f32], what: &str) -> Option<String> {
    let chosen = chosen_model(sh, english);
    let started = Instant::now();
    let (text, model) = {
        let mut s = lock(&sh.slots);
        let text = catch_unwind(AssertUnwindSafe(|| s.get(english, chosen).and_then(|r| r.transcribe(pcm)))).unwrap_or_else(|_| {
            (sh.log)("音声認識: 落ちた");
            None
        });
        (text, s.last_model().map_or("null", |m| m.id))
    };
    (sh.log)(&format!(
        "{model} {what}{}秒 -> {}ms {}",
        pcm.len() as f32 / SAMPLE_RATE as f32,
        started.elapsed().as_millis(),
        // 認識した文はログに残さない（個人の内容）。長さだけ
        text.as_deref().map_or("（なし）".to_string(), |s| format!("{}文字", s.chars().count()))
    ));
    text
}

// ---- 途中の文字のスレッド ----

fn partial_loop(sh: &Shared, mut reazon: Box<dyn PartialRecognizer>, rx: Receiver<PartialCmd>) {
    let mut cur: Option<(Arc<Rec>, Instant)> = None;
    loop {
        if sh.closed() {
            return;
        }
        let wait = cur.as_ref().map_or(POLL * 4, |(_, at)| at.saturating_duration_since(Instant::now()));
        match rx.recv_timeout(wait) {
            Ok(PartialCmd::Begin(r)) => {
                let english = r.english;
                let c = sh.config();
                let can = if english {
                    c.final_model_en.kind != Kind::Whisper && c.final_model_en.is_ready(&sh.data)
                } else {
                    reazon.is_ready()
                };
                cur = can.then(|| (r, Instant::now() + PARTIAL_INTERVAL));
                continue;
            }
            Ok(PartialCmd::Wake) => continue,
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        let Some((rec, at)) = &mut cur else { continue };
        if !sh.is_active(rec) {
            cur = None;
            continue;
        }
        if Instant::now() < *at {
            continue;
        }
        *at = Instant::now() + PARTIAL_INTERVAL;
        let pcm = rec.tail(PARTIAL_MAX_SAMPLES);
        let text = catch_unwind(AssertUnwindSafe(|| {
            if rec.english {
                // 確定のモデルを、今読んであれば使う（読まない・待たない。V7）。whisper は遅いので使わない
                // （設定を whisper から替えた直後は、読み直すまで whisper が残っている）。落ちて錠が毒になっても戻す
                let mut s = match sh.slots.try_lock() {
                    Ok(g) => g,
                    Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => return None,
                };
                let (model, r) = s.loaded(true)?;
                if model.kind == Kind::Whisper {
                    return None;
                }
                r.transcribe(&pcm)
            } else {
                reazon.recognize(&pcm)
            }
        }))
        .ok()
        .flatten();
        let Some(text) = text else { continue };
        if !sh.is_active(rec) {
            cur = None;
            continue;
        }
        lock(&rec.buf).last_partial = Some(text.clone());
        let english = rec.english;
        let id = rec.id();
        sh.deliver(VoiceEvent::Partial { rec: id, text: sh.spoken(text, english) });
    }
}

// ---- 予約（長押しの合図。V10） ----

#[derive(Default)]
struct SchedTable {
    by_time: BTreeSet<(Instant, u64)>,
    by_token: HashMap<u64, Instant>,
}

struct SchedShared {
    table: Mutex<SchedTable>,
    cv: Condvar,
    closed: AtomicBool,
}

impl SchedShared {
    fn close(&self) {
        let _g = lock(&self.table);
        self.closed.store(true, Ordering::SeqCst);
        self.cv.notify_all();
    }
}

struct DesktopScheduler {
    sh: Arc<SchedShared>,
}

impl Scheduler for DesktopScheduler {
    fn schedule(&mut self, ms: i64, token: u64) {
        let at = Instant::now() + Duration::from_millis(ms.max(0) as u64);
        let mut t = lock(&self.sh.table);
        if let Some(old) = t.by_token.insert(token, at) {
            t.by_time.remove(&(old, token));
        }
        t.by_time.insert((at, token));
        self.sh.cv.notify_all();
    }

    /// 表から消すだけ（起きている途中の呼び返しは待たない）
    fn cancel(&mut self, token: u64) {
        let mut t = lock(&self.sh.table);
        if let Some(at) = t.by_token.remove(&token) {
            t.by_time.remove(&(at, token));
        }
    }
}

impl Drop for DesktopScheduler {
    fn drop(&mut self) {
        self.sh.close();
    }
}

fn timer_loop(sched: &SchedShared, sh: &Shared) {
    loop {
        let token = {
            let mut t = lock(&sched.table);
            loop {
                if sched.closed.load(Ordering::SeqCst) || sh.closed() {
                    return;
                }
                let now = Instant::now();
                match t.by_time.iter().next().copied() {
                    Some((at, token)) if at <= now => {
                        t.by_time.remove(&(at, token));
                        t.by_token.remove(&token);
                        break token;
                    }
                    Some((at, _)) => t = sched.cv.wait_timeout(t, at - now).unwrap_or_else(|e| e.into_inner()).0,
                    None => t = sched.cv.wait(t).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        // 表の錠を放してから届ける
        sh.deliver(VoiceEvent::Timer { token });
    }
}
