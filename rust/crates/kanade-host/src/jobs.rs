//! 並べ替えの依頼の受け箱と作業のスレッド（docs/RUST-PHASE3A-DESIGN.md 4 章 R1〜R7）。
//!
//! - 受け箱は種類ごとに 1 つ（最新だけ残す）と、種類ごとの世代の数（R1）
//! - host（host の錠の中）は、受け箱の錠の中で「積む → 世代を +1 → 走っている仕事が止める対象なら cancel」（R2・審査 A1）。
//!   止める対象: 新しい並べ替えはどの仕事も、新しい予測は予測だけ
//! - 作業のスレッドは「取り出す（並べ替えが先）→ `clear_cancel` → 世代を読み、取り出した仕事の世代でなければ捨てる → 走らせる」（R3）。
//!   予測の仕事は、取り出した後に並べ替えの世代が進んでも捨てる（R2 で止める対象なので、cancel の間合いで結果が変わらないように）
//! - `Interrupted`・`Failed` は答えなし（R4）。答えは [`Deliver`] へ、仕事の最後の動作として渡す（R5・審査 A5）
//! - モデルは最初の仕事のときに作業のスレッドで開き、作業のスレッドだけが持って落とす（R6・R7）
//! - 受け箱は [`Jobs::start`] するまで何も積まない（Kotlin の `reranker == null` と同じ。依頼は捨てる）
//!
//! 錠の順: host の錠 → 受け箱の錠 → CancelHandle の錠。作業のスレッドは受け箱の錠を放してから host の錠を取る（`Deliver`）

use kanade_engine::{CandidateSource, ImeCommand};
use kanade_lm::reranker::CORRECT_LIMIT;
use kanade_lm::{CancelHandle, LanguageModel, LmError, RerankRequest, Reranker};
use kanade_text::U16String;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

pub type ModelBox = Box<dyn LanguageModel + Send>;
/// モデルを開く関数（作業のスレッドの最初の仕事のときに 1 回だけ呼ぶ）
pub type OpenModel = Box<dyn FnOnce() -> Result<ModelBox, String> + Send>;
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 答えを届ける先（`Host`）。作業のスレッドは受け箱の錠を持たずに呼ぶ
pub trait Deliver: Send + Sync {
    fn reranked(&self, id: i64, ranked: Vec<U16String>);
    fn predictions(&self, id: i64, ranked: Vec<U16String>);
}

/// 作業のスレッドの設定
pub struct WorkerConfig {
    /// 文全体の依頼を「確かめて直す」で（Kotlin の `ZenzReranker.correct`。`zenz_mode=CORRECT`）
    pub correct: bool,
    /// 確かめて直すで、1位の続きを辞書から引く（エンジンと同じもの。None なら並べ替えだけ）
    pub source: Option<Arc<dyn CandidateSource>>,
    pub reranker: Reranker,
    /// engine.log へ 1 行
    pub log: Log,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        WorkerConfig { correct: true, source: None, reranker: Reranker::default(), log: Arc::new(|_| {}) }
    }
}

/// zenz のスレッド数の既定（`min(2, CPU 数)`。`KANADE_ZENZ_THREADS` で替えられる。R6）
pub fn default_threads() -> i32 {
    if let Some(n) = std::env::var("KANADE_ZENZ_THREADS").ok().and_then(|s| s.parse::<i32>().ok()) {
        return n.max(1);
    }
    std::thread::available_parallelism().map_or(1, |n| n.get().min(2) as i32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rerank,
    Predict,
}

/// 作業のスレッドの数（試験・zenz-stress が読む）
#[derive(Default)]
pub struct Stats {
    /// 走り切って答えを出した仕事
    pub done: AtomicU64,
    /// 走り切って答えが無かった仕事（予測にモデルが対応しないなど）
    pub empty: AtomicU64,
    /// 中断で抜けた仕事（並べ替え・予測）
    pub interrupted_rerank: AtomicU64,
    pub interrupted_predict: AtomicU64,
    /// 取り出した後に世代が進んでいて、走らせずに捨てた仕事
    pub discarded: AtomicU64,
    pub failed: AtomicU64,
    /// host が走っている仕事へ出した cancel の数
    pub cancels: AtomicU64,
    /// cancel から中断で抜けるまで（µs）
    pub cancel_latency_us: Mutex<Vec<u64>>,
}

#[derive(Default)]
struct Inbox {
    /// 文・文節の並べ替え（`RequestRerank`）と、その世代
    rerank: Option<(u64, ImeCommand)>,
    /// 予測の並べ替え（`RequestPredictionRank`）と、その世代
    predict: Option<(u64, ImeCommand)>,
    /// いま走っている仕事の種類（取り出してから終わるまで）
    running: Option<Kind>,
    /// モデルを開いた後の中断の取っ手（R6）
    cancel: Option<CancelHandle>,
    /// 最後に出した cancel の時刻（中断までの時間を測る）
    cancel_at: Option<Instant>,
    closed: bool,
}

#[derive(Default)]
pub struct Jobs {
    enabled: AtomicBool,
    /// 文全体の依頼を「確かめて直す」で行うか（設定の読み直しで替わる。`start` で `WorkerConfig.correct` を入れる）
    correct: AtomicBool,
    inbox: Mutex<Inbox>,
    wake: Condvar,
    rerank_gen: AtomicU64,
    predict_gen: AtomicU64,
    /// 作業のスレッドが終わった知らせ（close が待つ）
    done: Mutex<Option<mpsc::Receiver<()>>>,
    stats: Stats,
}

impl Jobs {
    pub fn new() -> Self {
        Self::default()
    }

    /// 積むだけにする（作業のスレッドなし。単体試験用）
    pub fn enable(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    pub fn set_correct(&self, on: bool) {
        self.correct.store(on, Ordering::SeqCst);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 走っている仕事を止める（受け箱の錠の中で呼ぶ。審査 A1）
    fn cancel_locked(&self, b: &mut Inbox) {
        if let Some(h) = &b.cancel {
            self.stats.cancels.fetch_add(1, Ordering::Relaxed);
            b.cancel_at = Some(Instant::now());
            h.cancel();
        }
    }

    /// 並べ替えの依頼を積む（前のものは捨てて上書き）。走っている仕事は種類を問わず止める（R2）
    pub fn push_rerank(&self, cmd: ImeCommand) {
        if !self.enabled() {
            return;
        }
        let mut b = self.lock();
        if b.closed {
            return;
        }
        let g = self.rerank_gen.fetch_add(1, Ordering::SeqCst) + 1;
        b.rerank = Some((g, cmd));
        if b.running.is_some() {
            self.cancel_locked(&mut b);
        }
        self.wake.notify_all();
    }

    /// 予測の並べ替えの依頼を積む。走っている予測だけ止める（R2）
    pub fn push_prediction(&self, cmd: ImeCommand) {
        if !self.enabled() {
            return;
        }
        let mut b = self.lock();
        if b.closed {
            return;
        }
        let g = self.predict_gen.fetch_add(1, Ordering::SeqCst) + 1;
        b.predict = Some((g, cmd));
        if b.running == Some(Kind::Predict) {
            self.cancel_locked(&mut b);
        }
        self.wake.notify_all();
    }

    /// 取り出す（並べ替えを予測より先に。R3）。世代つき。作業のスレッドの無い受け箱（単体試験）だけが使う
    pub fn take(&self) -> Option<(u64, ImeCommand)> {
        let mut b = self.lock();
        b.rerank.take().or_else(|| b.predict.take())
    }

    pub fn rerank_gen(&self) -> u64 {
        self.rerank_gen.load(Ordering::SeqCst)
    }

    pub fn predict_gen(&self) -> u64 {
        self.predict_gen.load(Ordering::SeqCst)
    }

    /// 作業のスレッドを起こし、受け箱を開ける。2 回目以降は何もしない（false）
    pub fn start(self: &Arc<Self>, open: OpenModel, cfg: WorkerConfig, deliver: Weak<dyn Deliver>) -> std::io::Result<bool> {
        let mut done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        if done.is_some() || self.lock().closed {
            return Ok(false);
        }
        self.correct.store(cfg.correct, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        let jobs = self.clone();
        std::thread::Builder::new()
            .name("kanade-rerank".into())
            .spawn(move || {
                Worker { jobs: &jobs, cfg, deliver }.run(open);
                let _ = tx.send(());
            })?;
        *done = Some(rx);
        self.enable();
        Ok(true)
    }

    /// 閉じた印を立てて走っている仕事を止める（待たない。`Host` の Drop）
    pub fn shutdown(&self) {
        let mut b = self.lock();
        b.closed = true;
        b.rerank = None;
        b.predict = None;
        if b.running.is_some() {
            self.cancel_locked(&mut b);
        }
        self.wake.notify_all();
    }

    /// 閉じる（R7）。閉じた印・cancel のあと、作業のスレッドの終わりを `timeout` まで待つ。
    /// 終わったら true。時間切れならスレッドは放っておく（使用中のモデルを別のスレッドから free しない）
    pub fn close(&self, timeout: Duration) -> bool {
        self.shutdown();
        let rx = self.done.lock().unwrap_or_else(|e| e.into_inner()).take();
        match rx {
            None => true,
            Some(rx) => !matches!(rx.recv_timeout(timeout), Err(mpsc::RecvTimeoutError::Timeout)),
        }
    }
}

struct Worker<'a> {
    jobs: &'a Jobs,
    cfg: WorkerConfig,
    deliver: Weak<dyn Deliver>,
}

/// 取り出した仕事
struct Job {
    kind: Kind,
    gen: u64,
    /// 取り出したときの並べ替えの世代（予測の仕事が捨てるかどうかに使う）
    rerank_gen: u64,
    cmd: ImeCommand,
}

impl Worker<'_> {
    /// 仕事を待って取り出す。閉じたら None
    fn next(&self) -> Option<Job> {
        let j = self.jobs;
        let mut b = j.lock();
        loop {
            if b.closed {
                return None;
            }
            let (kind, item) = if let Some(x) = b.rerank.take() {
                (Kind::Rerank, x)
            } else if let Some(x) = b.predict.take() {
                (Kind::Predict, x)
            } else {
                b = j.wake.wait(b).unwrap_or_else(|e| e.into_inner());
                continue;
            };
            b.running = Some(kind);
            return Some(Job { kind, gen: item.0, rerank_gen: j.rerank_gen(), cmd: item.1 });
        }
    }

    fn stale(&self, job: &Job) -> bool {
        match job.kind {
            Kind::Rerank => self.jobs.rerank_gen() != job.gen,
            Kind::Predict => self.jobs.predict_gen() != job.gen || self.jobs.rerank_gen() != job.rerank_gen,
        }
    }

    fn finish(&self, interrupted: bool) {
        let mut b = self.jobs.lock();
        b.running = None;
        let at = b.cancel_at.take();
        drop(b);
        if let (true, Some(at)) = (interrupted, at) {
            let us = at.elapsed().as_micros() as u64;
            self.jobs.stats.cancel_latency_us.lock().unwrap_or_else(|e| e.into_inner()).push(us);
        }
    }

    fn run(self, open: OpenModel) {
        let j = self.jobs;
        let mut open = Some(open);
        let mut model: Option<ModelBox> = None;
        let mut last_fail: Option<(String, u64)> = None;
        while let Some(job) = self.next() {
            if model.is_none() {
                let started = Instant::now();
                match (open.take().expect("開くのは 1 回"))() {
                    Ok(m) => {
                        (self.cfg.log)(&format!("zenz を読んだ {}ms", started.elapsed().as_millis()));
                        // 取っ手を受け箱の錠の中で置く → clear_cancel → 世代を読む（審査 A4）
                        let mut b = j.lock();
                        b.cancel = Some(m.canceller());
                        let closed = b.closed;
                        drop(b);
                        model = Some(m);
                        if closed {
                            break;
                        }
                    }
                    Err(e) => {
                        (self.cfg.log)(&format!("zenz を読めない: {e}"));
                        j.enabled.store(false, Ordering::SeqCst);
                        let mut b = j.lock();
                        b.rerank = None;
                        b.predict = None;
                        b.running = None;
                        break;
                    }
                }
            }
            let m = model.as_mut().expect("開いた");
            m.clear_cancel();
            if self.stale(&job) {
                j.stats.discarded.fetch_add(1, Ordering::Relaxed);
                self.finish(false);
                continue;
            }
            // 作業が panic しても running が残って並べ替えが永久に止まらないようにする
            let res = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.work(m.as_mut(), &job.cmd))) {
                Ok(r) => r,
                Err(_) => {
                    (self.cfg.log)("zenz の作業が落ちた（この依頼は捨てて続ける）");
                    Ok(None)
                }
            };
            self.finish(res == Err(LmError::Interrupted));
            match res {
                Ok(Some(ranked)) => {
                    if let Some((msg, n)) = last_fail.take() {
                        if n > 1 {
                            (self.cfg.log)(&format!("{msg}（続けて {n} 回）"));
                        }
                    }
                    j.stats.done.fetch_add(1, Ordering::Relaxed);
                    if j.lock().closed {
                        continue;
                    }
                    // 最後の動作（R5・審査 A5）。upgrade した Arc はここで落ちる。Host の Drop は待たないので、
                    // 作業のスレッドの上で落ちても自分を待たない
                    if let Some(d) = self.deliver.upgrade() {
                        match job.kind {
                            Kind::Rerank => d.reranked(id_of(&job.cmd), ranked),
                            Kind::Predict => d.predictions(id_of(&job.cmd), ranked),
                        }
                    }
                }
                Ok(None) => {
                    j.stats.empty.fetch_add(1, Ordering::Relaxed);
                }
                Err(LmError::Interrupted) => {
                    let c = match job.kind {
                        Kind::Rerank => &j.stats.interrupted_rerank,
                        Kind::Predict => &j.stats.interrupted_predict,
                    };
                    c.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => {
                    j.stats.failed.fetch_add(1, Ordering::Relaxed);
                    let msg = format!("zenz の失敗: {e}");
                    match &mut last_fail {
                        Some((m, n)) if *m == msg => *n += 1,
                        _ => {
                            (self.cfg.log)(&msg);
                            last_fail = Some((msg, 1));
                        }
                    }
                }
            }
        }
        // モデルを落とすのは作業のスレッドだけ（R7）。取っ手は先に外す（落とした後の cancel は何もしない作りだが、触らせない）
        j.lock().cancel = None;
        drop(model);
    }

    /// 1 つの仕事（Kotlin の `ZenzReranker.rerank`・`rankPredictions`）。None は答えなし
    fn work(&self, m: &mut (dyn LanguageModel + Send), cmd: &ImeCommand) -> Result<Option<Vec<U16String>>, LmError> {
        let r = &self.cfg.reranker;
        match cmd {
            ImeCommand::RequestRerank { left_context, reading, candidates, right_context, sentence, .. } => {
                let req = RerankRequest {
                    left_context: left_context.clone(),
                    reading: reading.clone(),
                    candidates: candidates.clone(),
                    right_context: right_context.clone(),
                    sentence: *sentence,
                };
                let ranked = match (&self.cfg.source, self.jobs.correct.load(Ordering::SeqCst)) {
                    (Some(s), true) => {
                        let mut c = |p: &[u16]| s.convert_with_prefix(&req.reading, p).map(|c| c.text());
                        let mut cost = |reading: &[u16], text: &[u16]| s.cost(reading, text);
                        r.rerank_request(m, &req, CORRECT_LIMIT, Some(&mut c), Some(&mut cost))?
                    }
                    _ => r.rerank_request(m, &req, 0, None, None)?,
                };
                Ok(Some(ranked))
            }
            ImeCommand::RequestPredictionRank { left_context, items, .. } => r.rank_predictions(m, left_context, items),
            _ => Ok(None),
        }
    }
}

fn id_of(c: &ImeCommand) -> i64 {
    match c {
        ImeCommand::RequestRerank { id, .. } | ImeCommand::RequestPredictionRank { id, .. } => *id,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    fn rerank(id: i64) -> ImeCommand {
        ImeCommand::RequestRerank {
            id,
            left_context: vec![],
            reading: u16s("あ"),
            candidates: vec![],
            right_context: vec![],
            sentence: false,
        }
    }

    fn pred(id: i64) -> ImeCommand {
        ImeCommand::RequestPredictionRank { id, left_context: vec![], items: vec![] }
    }

    #[test]
    fn disabled_inbox_drops_everything() {
        let j = Jobs::new();
        j.push_rerank(rerank(1));
        assert!(j.take().is_none());
        assert_eq!(j.rerank_gen(), 0);
    }

    #[test]
    fn newest_wins_per_kind_and_rerank_goes_first() {
        let j = Jobs::new();
        j.enable();
        j.push_prediction(pred(1));
        j.push_rerank(rerank(2));
        j.push_rerank(rerank(3));
        j.push_prediction(pred(4));
        assert_eq!((j.rerank_gen(), j.predict_gen()), (2, 2));
        let (g, c) = j.take().unwrap();
        assert_eq!((g, c), (2, rerank(3)));
        let (g, c) = j.take().unwrap();
        assert_eq!((g, c), (2, pred(4)));
        assert!(j.take().is_none());
    }
}
