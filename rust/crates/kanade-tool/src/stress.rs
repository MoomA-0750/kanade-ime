//! `zenz-stress`: 本物の zenz で中断を繰り返す（docs/RUST-PHASE3A-DESIGN.md 4 章「中断の試験」2）。
//!
//! 評価セットの各文を、打つように読みの頭から 1 文字ずつ伸ばして依頼する（並べ替え＝確かめて直す L=3 の文全体の依頼と、
//! 予測の並べ替え）。依頼の間は 0〜80ms の乱数（種固定）。文の最後の依頼だけ答えを待つ（2 秒で失敗）。
//! 同じ依頼を止めずに順に流した答え（基準）と比べる:
//! (a) 固まらない、(b) 届いた答えが基準と同じ（止めた仕事が部分の答えを返さない）、(c) 文の最後の答えの 1 位の違いは 2 文まで

use crate::lm::{load_cases, open_zenz};
use kanade_convert::KanaKanjiConverter;
use kanade_engine::{CandidateSource, Conversion, ImeCommand, Segment};
use kanade_host::jobs::{Deliver, Jobs, ModelBox, WorkerConfig};
use kanade_lm::reranker::CORRECT_LIMIT;
use kanade_lm::{LanguageModel, RerankRequest, Reranker};
use kanade_text::{esc, lossy, U16String};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// 確かめて直すが使う「接頭辞で探し直す」だけを持つ辞書（eval-zenzai の `run_mode` と同じ探し直し）
struct PrefixOnly(Arc<KanaKanjiConverter>);

impl CandidateSource for PrefixOnly {
    fn convert(&self, _: &[u16], _: i32) -> Vec<Conversion> {
        Vec::new()
    }
    fn segment_candidates(&self, _: &[u16], _: i32) -> Vec<U16String> {
        Vec::new()
    }
    fn convert_with_prefix(&self, reading: &[u16], prefix: &[u16]) -> Option<Conversion> {
        let c = self.0.convert_with_prefix(reading, prefix)?;
        Some(Conversion::new(vec![Segment { reading: reading.to_vec(), surface: c.text() }]))
    }
}

#[derive(Default)]
struct Got {
    answers: Mutex<HashMap<(bool, i64), Vec<U16String>>>,
    cv: Condvar,
}

impl Deliver for Got {
    fn reranked(&self, id: i64, ranked: Vec<U16String>) {
        self.answers.lock().unwrap().insert((false, id), ranked);
        self.cv.notify_all();
    }
    fn predictions(&self, id: i64, ranked: Vec<U16String>) {
        self.answers.lock().unwrap().insert((true, id), ranked);
        self.cv.notify_all();
    }
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }
}

/// 1 つの依頼（並べ替えと予測の組。id は並べ替えが奇数、予測が偶数）
struct Req {
    case: usize,
    last: bool,
    rerank: ImeCommand,
    predict: Option<ImeCommand>,
}

pub struct StressReport {
    pub sentences: usize,
    pub requests: usize,
    /// 文の最後の依頼で、1 位が基準と違った文
    pub final_differ: Vec<String>,
    /// 届いた答え（最後の依頼以外も）のうち、基準と違ったもの
    pub answer_differ: Vec<String>,
    pub delivered_rerank: usize,
    pub delivered_predict: usize,
    /// 2 秒で答えが来なかった文
    pub stuck: Vec<String>,
    pub interrupted_rerank: u64,
    pub interrupted_predict: u64,
    pub discarded: u64,
    pub cancels: u64,
    pub latency_us: Vec<u64>,
    pub final_wait_ms: Vec<f64>,
}

impl StressReport {
    pub fn ok(&self) -> bool {
        self.stuck.is_empty() && self.final_differ.len() <= 2 && self.answer_differ.is_empty() && self.sentences > 0
    }
}

fn pct(v: &[u64], p: usize) -> u64 {
    let mut v = v.to_vec();
    v.sort_unstable();
    v.get((v.len() * p / 100).min(v.len().saturating_sub(1))).copied().unwrap_or(0)
}

impl std::fmt::Display for StressReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut w = self.final_wait_ms.clone();
        w.sort_by(f64::total_cmp);
        let wp = |p: usize| w.get((w.len() * p / 100).min(w.len().saturating_sub(1))).copied().unwrap_or(0.0);
        writeln!(f, "文 {}、依頼 {}（並べ替えと予測の組）", self.sentences, self.requests)?;
        writeln!(f, "届いた答え: 並べ替え {}、予測 {}。基準と違う答え {}", self.delivered_rerank, self.delivered_predict, self.answer_differ.len())?;
        writeln!(f, "文の最後の 1 位が基準と違う文: {}（2 文まで合格）", self.final_differ.len())?;
        writeln!(f, "固まった文（2 秒で答えなし）: {}", self.stuck.len())?;
        writeln!(
            f,
            "中断: 並べ替え {}、予測 {}（cancel {} 回）。取り出した後に捨てた {}",
            self.interrupted_rerank, self.interrupted_predict, self.cancels, self.discarded
        )?;
        writeln!(
            f,
            "cancel から中断で抜けるまで: 中央値 {:.1}ms、95% {:.1}ms、最大 {:.1}ms（{} 回）",
            pct(&self.latency_us, 50) as f64 / 1000.0,
            pct(&self.latency_us, 95) as f64 / 1000.0,
            pct(&self.latency_us, 100) as f64 / 1000.0,
            self.latency_us.len()
        )?;
        writeln!(f, "最後の依頼から答えまで: 中央値 {:.1}ms、95% {:.1}ms、最大 {:.1}ms", wp(50), wp(95), wp(100))?;
        for d in self.stuck.iter().chain(&self.final_differ).chain(&self.answer_differ) {
            writeln!(f, "  {d}")?;
        }
        Ok(())
    }
}

fn requests(conv: &KanaKanjiConverter, cases: &[kanade_text::U16String]) -> Vec<Req> {
    let mut out = Vec::new();
    let mut id = 1i64;
    for (ci, reading) in cases.iter().enumerate() {
        for k in 1..=reading.len() {
            let r = &reading[..k];
            let cands: Vec<U16String> = conv.convert(r, 10).iter().map(|c| c.text()).collect();
            if cands.is_empty() {
                continue;
            }
            let last = k == reading.len();
            let items: Vec<(U16String, U16String)> = cands.iter().take(5).map(|c| (r.to_vec(), c.clone())).collect();
            out.push(Req {
                case: ci,
                last,
                rerank: ImeCommand::RequestRerank {
                    id,
                    left_context: vec![],
                    reading: r.to_vec(),
                    candidates: cands,
                    right_context: vec![],
                    sentence: true,
                },
                // 最後の依頼は予測を付けない（最後の並べ替えの答えだけを待つ）
                predict: (!last).then(|| ImeCommand::RequestPredictionRank { id: id + 1, left_context: vec![], items }),
            });
            id += 2;
        }
    }
    out
}

fn id_of(c: &ImeCommand) -> i64 {
    match c {
        ImeCommand::RequestRerank { id, .. } | ImeCommand::RequestPredictionRank { id, .. } => *id,
        _ => 0,
    }
}

/// (予測か, id) → 答え
type Answers = HashMap<(bool, i64), Option<Vec<U16String>>>;

/// 止めずに順に流した答え（作業のスレッドと同じ口: `rerank_request`・`rank_predictions`）
fn baseline(m: &mut dyn LanguageModel, conv: &KanaKanjiConverter, reqs: &[Req]) -> Result<Answers, String> {
    let r = Reranker::default();
    let mut out = HashMap::new();
    for q in reqs {
        if let ImeCommand::RequestRerank { id, left_context, reading, candidates, right_context, sentence } = &q.rerank {
            let req = RerankRequest {
                left_context: left_context.clone(),
                reading: reading.clone(),
                candidates: candidates.clone(),
                right_context: right_context.clone(),
                sentence: *sentence,
            };
            m.clear_cancel();
            let mut c = |p: &[u16]| conv.convert_with_prefix(reading, p).map(|c| c.text());
            let mut cost = |reading: &[u16], text: &[u16]| {
                conv.convert_with_prefix(reading, text).filter(|c| c.text() == text).map(|c| c.cost)
            };
            let v = r.rerank_request(m, &req, CORRECT_LIMIT, Some(&mut c), Some(&mut cost)).map_err(|e| format!("基準 {}: {e}", lossy(reading)))?;
            out.insert((false, *id), Some(v));
        }
        if let Some(ImeCommand::RequestPredictionRank { id, left_context, items }) = &q.predict {
            m.clear_cancel();
            let v = r.rank_predictions(m, left_context, items).map_err(|e| format!("基準の予測: {e}"))?;
            out.insert((true, *id), v);
        }
    }
    Ok(out)
}

pub fn zenz_stress(root: &Path, conv: KanaKanjiConverter, tsv: &Path, limit: Option<usize>) -> Result<StressReport, String> {
    let text = std::fs::read_to_string(tsv).map_err(|e| format!("{} を読めない: {e}", tsv.display()))?;
    let mut cases: Vec<U16String> = load_cases(&text).into_iter().map(|c| c.input).collect();
    if let Some(n) = limit {
        cases.truncate(n);
    }
    let reqs = requests(&conv, &cases);
    let t = Instant::now();
    let base = {
        let mut m = open_zenz(root)?;
        baseline(&mut m, &conv, &reqs)?
    };
    eprintln!("基準を流した（依頼 {}、{:.1}s）", reqs.len(), t.elapsed().as_secs_f64());

    let conv = Arc::new(conv);
    let jobs = Arc::new(Jobs::new());
    let got = Arc::new(Got::default());
    let d: Arc<dyn Deliver> = got.clone();
    let root2 = root.to_path_buf();
    let log: kanade_host::jobs::Log = Arc::new(|s| eprintln!("作業のスレッド: {s}"));
    let cfg = WorkerConfig { correct: true, source: Some(Arc::new(PrefixOnly(conv.clone()))), reranker: Reranker::default(), log };
    jobs.start(Box::new(move || open_zenz(&root2).map(|m| Box::new(m) as ModelBox)), cfg, Arc::downgrade(&d))
        .map_err(|e| format!("作業のスレッドを起こせない: {e}"))?;

    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut stuck = Vec::new();
    let mut waits = Vec::new();
    for q in &reqs {
        jobs.push_rerank(q.rerank.clone());
        if let Some(p) = &q.predict {
            jobs.push_prediction(p.clone());
        }
        if q.last {
            let id = id_of(&q.rerank);
            let t = Instant::now();
            let mut a = got.answers.lock().unwrap();
            while !a.contains_key(&(false, id)) && t.elapsed() < Duration::from_secs(2) {
                a = got.cv.wait_timeout(a, Duration::from_millis(50)).unwrap().0;
            }
            if a.contains_key(&(false, id)) {
                waits.push(t.elapsed().as_secs_f64() * 1000.0);
            } else {
                stuck.push(format!("固まった: 文 {}（{}）", q.case, lossy(&cases[q.case])));
            }
        } else {
            std::thread::sleep(Duration::from_millis(rng.below(81)));
        }
    }
    if !jobs.close(Duration::from_secs(2)) {
        stuck.push("作業のスレッドが 2 秒で終わらない".into());
    }

    let answers = got.answers.lock().unwrap().clone();
    let mut final_differ = Vec::new();
    let mut answer_differ = Vec::new();
    for q in &reqs {
        let rid = id_of(&q.rerank);
        if let Some(a) = answers.get(&(false, rid)) {
            let want = base.get(&(false, rid)).cloned().flatten().unwrap_or_default();
            if q.last {
                if a.first() != want.first() {
                    final_differ.push(format!(
                        "文 {}（{}）: 基準 {} / 止めた後 {}",
                        q.case,
                        lossy(&cases[q.case]),
                        want.first().map_or("!".into(), |s| esc(s)),
                        a.first().map_or("!".into(), |s| esc(s))
                    ));
                }
            } else if *a != want {
                answer_differ.push(format!("並べ替え id {rid}（{}）: 基準の 1 位 {} / 届いた 1 位 {}", lossy(&cases[q.case]), want.first().map_or("!".into(), |s| esc(s)), a.first().map_or("!".into(), |s| esc(s))));
            }
        }
        if let Some(p) = &q.predict {
            let pid = id_of(p);
            if let Some(a) = answers.get(&(true, pid)) {
                let want = base.get(&(true, pid)).cloned().flatten();
                if want.as_ref() != Some(a) {
                    answer_differ.push(format!("予測 id {pid}（{}）", lossy(&cases[q.case])));
                }
            }
        }
    }
    let s = jobs.stats();
    let rep = StressReport {
        sentences: cases.len(),
        requests: reqs.len(),
        final_differ,
        answer_differ,
        delivered_rerank: answers.keys().filter(|k| !k.0).count(),
        delivered_predict: answers.keys().filter(|k| k.0).count(),
        stuck,
        interrupted_rerank: s.interrupted_rerank.load(Ordering::SeqCst),
        interrupted_predict: s.interrupted_predict.load(Ordering::SeqCst),
        discarded: s.discarded.load(Ordering::SeqCst),
        cancels: s.cancels.load(Ordering::SeqCst),
        latency_us: s.cancel_latency_us.lock().unwrap().clone(),
        final_wait_ms: waits,
    };
    Ok(rep)
}
