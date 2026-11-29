//! 並べ替えの作業のスレッドと中断の決まりの試験（docs/RUST-PHASE3A-DESIGN.md 4 章「中断の試験」1・4）。
//! 偽の言語モデルは、旗を見ながら回る。旗の上げ下ろしと「走り切った」の判定は同じ錠の中で行う

use kanade_dict::EmojiShortcodes;
use kanade_engine::{Engine, EngineSettings, FakeSource, ImeCommand};
use kanade_host::jobs::{Deliver, Jobs, ModelBox, OpenModel, WorkerConfig};
use kanade_host::{Client, Host};
use kanade_lm::{CancelHandle, LanguageModel, LmError};
use kanade_text::{u16s, U16String};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 種固定の xorshift
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn spin(us: u64) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_micros(us) {
        std::hint::spin_loop();
    }
}

/// 試験の側から見える偽のモデルの様子
#[derive(Default)]
struct Shared {
    /// 旗（錠の中で上げ下ろしし、走り切ったかどうかもこの錠の中で決める）
    flag: Mutex<bool>,
    /// host 役が積み始めた依頼の数（積む前に +1）と、積み終えた数（積んだ後に +1）
    rerank_pre: AtomicU64,
    rerank_post: AtomicU64,
    predict_pre: AtomicU64,
    predict_post: AtomicU64,
    /// clear_cancel のときの「積み始めた数」
    snap: Mutex<(u64, u64)>,
    /// モデルを開いた
    opened: AtomicBool,
    /// 積み終えた依頼のうち一番新しい id（種類ごと）
    rerank_latest: AtomicI64,
    predict_latest: AtomicI64,
    /// 最新でない仕事が走り切った回数（(b)。0 でなければ決まりが破れている）
    stale_completed: AtomicU64,
    completed: AtomicU64,
    interrupted: AtomicU64,
    verify_calls: AtomicU64,
    dropped: AtomicBool,
    /// 1 つの仕事の長さ（µs）の上限。0 なら回らない
    max_us: AtomicU64,
    seed: Mutex<u64>,
}

struct Fake {
    sh: Arc<Shared>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.sh.dropped.store(true, Ordering::SeqCst);
    }
}

impl Fake {
    /// 旗を見ながら回る。走り切ったら、clear_cancel の後に積み始めて、もう積み終えた依頼が無いかを錠の中で確かめる。
    /// そういう依頼は受け箱の錠の中で（clear_cancel の後に）この仕事へ cancel を出し終えているので、走り切ってはいけない
    fn busy(&self, predict: bool, id: i64) -> Result<(), LmError> {
        let us = {
            let mut s = self.sh.seed.lock().unwrap();
            let mut r = Rng(*s);
            let v = r.below(self.sh.max_us.load(Ordering::SeqCst) + 1);
            *s = r.0;
            v
        };
        let t = Instant::now();
        loop {
            {
                let f = self.sh.flag.lock().unwrap();
                if *f {
                    self.sh.interrupted.fetch_add(1, Ordering::SeqCst);
                    return Err(LmError::Interrupted);
                }
                if t.elapsed() >= Duration::from_micros(us) {
                    let (r0, p0) = *self.sh.snap.lock().unwrap();
                    let r1 = self.sh.rerank_post.load(Ordering::SeqCst);
                    let p1 = self.sh.predict_post.load(Ordering::SeqCst);
                    // 並べ替えは新しい並べ替えで、予測は新しい並べ替え・予測で止まるはず
                    // 同じ種類の、より新しい依頼を積み終えていたら最新でない（その依頼が受け箱の錠の中にいたのはこの仕事を
                    // 取り出した後なので、cancel か世代の確かめで止まるはず）
                    let newer = if predict {
                        self.sh.predict_latest.load(Ordering::SeqCst)
                    } else {
                        self.sh.rerank_latest.load(Ordering::SeqCst)
                    } > id;
                    if newer || r1 > r0 || (predict && p1 > p0) {
                        eprintln!("最新でない仕事が走り切った: id {id} 予測 {predict} 並べ替え {r0}→{r1} 予測 {p0}→{p1}");
                        self.sh.stale_completed.fetch_add(1, Ordering::SeqCst);
                    }
                    self.sh.completed.fetch_add(1, Ordering::SeqCst);
                    return Ok(());
                }
            }
            spin(2);
        }
    }
}

impl LanguageModel for Fake {
    /// 後ろの候補ほど高い点（並べ替えると逆の順になる）
    fn score(&mut self, _: &[u16], reading: &[u16], c: &[U16String], _: &[u16]) -> Result<Vec<f32>, LmError> {
        self.busy(false, id_in(reading))?;
        Ok((0..c.len()).map(|i| i as f32 * 10.0).collect())
    }
    fn generate(&mut self, _: &[u16], _: &[u16], _: &[u16]) -> Result<Option<U16String>, LmError> {
        Ok(None)
    }
    fn score_readings(&mut self, left: &[u16], items: &[(U16String, U16String)]) -> Result<Option<Vec<f32>>, LmError> {
        self.busy(true, id_in(left))?;
        Ok(Some((0..items.len()).map(|i| i as f32 * 10.0).collect()))
    }
    fn verify(&mut self, _: &[u16], _: &[u16], _: &[u16], _: &[u16]) -> Result<U16String, LmError> {
        self.sh.verify_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Vec::new())
    }
    fn canceller(&self) -> CancelHandle {
        let sh = self.sh.clone();
        CancelHandle::from_fn(move || *sh.flag.lock().unwrap() = true)
    }
    fn clear_cancel(&mut self) {
        // 取り出してから旗を下ろすまでの間を、乱数で少し広げる（その間の依頼を世代の確かめが捨てるかを見る）
        let us = {
            let mut sd = self.sh.seed.lock().unwrap();
            let mut r = Rng(*sd ^ 0x5555);
            let v = r.below(20);
            *sd = r.0;
            v
        };
        spin(us);
        let mut f = self.sh.flag.lock().unwrap();
        *f = false;
        *self.sh.snap.lock().unwrap() =
            (self.sh.rerank_pre.load(Ordering::SeqCst), self.sh.predict_pre.load(Ordering::SeqCst));
    }
}

fn opener(sh: &Arc<Shared>) -> OpenModel {
    let sh = sh.clone();
    Box::new(move || {
        sh.opened.store(true, Ordering::SeqCst);
        Ok(Box::new(Fake { sh }) as ModelBox)
    })
}

/// 偽のモデルが仕事の id を知るため、読み（予測は左の文脈）に id を書く。Host の試験の依頼は数字でないので 0
fn id_in(s: &[u16]) -> i64 {
    String::from_utf16_lossy(s).parse().unwrap_or(0)
}

fn rerank(id: i64) -> ImeCommand {
    ImeCommand::RequestRerank {
        id,
        left_context: vec![],
        reading: u16s(&id.to_string()),
        candidates: vec![u16s("A"), u16s("B")],
        right_context: vec![],
        sentence: false,
    }
}

fn pred(id: i64) -> ImeCommand {
    ImeCommand::RequestPredictionRank {
        id,
        left_context: u16s(&id.to_string()),
        items: vec![(u16s("よ"), u16s("P")), (u16s("よみ"), u16s("Q"))],
    }
}

/// 届いた答え
#[derive(Default)]
struct Got {
    rerank: Mutex<Vec<(i64, Vec<U16String>)>>,
    predict: Mutex<Vec<(i64, Vec<U16String>)>>,
    /// 届いたときに積み直す依頼の id（(f)。0 なら積まない）
    again: AtomicI64,
    jobs: Mutex<Option<Arc<Jobs>>>,
}

impl Deliver for Got {
    fn reranked(&self, id: i64, ranked: Vec<U16String>) {
        self.rerank.lock().unwrap().push((id, ranked));
        let again = self.again.swap(0, Ordering::SeqCst);
        if again != 0 {
            // host の deliver が出した依頼と同じ: 届ける途中で積む
            if let Some(j) = self.jobs.lock().unwrap().as_ref() {
                j.push_rerank(rerank(again));
            }
        }
    }
    fn predictions(&self, id: i64, ranked: Vec<U16String>) {
        self.predict.lock().unwrap().push((id, ranked));
    }
}

fn start(sh: &Arc<Shared>) -> (Arc<Jobs>, Arc<Got>) {
    let jobs = Arc::new(Jobs::new());
    let got = Arc::new(Got::default());
    *got.jobs.lock().unwrap() = Some(jobs.clone());
    let d: Arc<dyn Deliver> = got.clone();
    assert!(jobs.start(opener(sh), WorkerConfig::default(), Arc::downgrade(&d)).unwrap());
    (jobs, got)
}

fn wait_until(limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < limit {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    f()
}

fn push_r(jobs: &Jobs, sh: &Shared, id: i64) {
    sh.rerank_pre.fetch_add(1, Ordering::SeqCst);
    jobs.push_rerank(rerank(id));
    sh.rerank_latest.store(id, Ordering::SeqCst);
    sh.rerank_post.fetch_add(1, Ordering::SeqCst);
}

fn push_p(jobs: &Jobs, sh: &Shared, id: i64) {
    sh.predict_pre.fetch_add(1, Ordering::SeqCst);
    jobs.push_prediction(pred(id));
    sh.predict_latest.store(id, Ordering::SeqCst);
    sh.predict_post.fetch_add(1, Ordering::SeqCst);
}

/// (a)(b): 依頼と中断を 2 万回、乱数の間合いで混ぜる。最後の依頼は必ず届き、最新でない仕事は走り切らない
#[test]
fn storm_last_request_always_arrives_and_stale_never_completes() {
    for seed in [0x1234_5678_9abc_def1u64, 0x0bad_cafe_f00d_1234, 0x7777_0000_3333_9999] {
        storm(seed);
    }
}

fn storm(seed: u64) {
    let sh = Arc::new(Shared { max_us: AtomicU64::new(150), seed: Mutex::new(seed ^ 0x9e37_79b9_7f4a_7c15), ..Default::default() });
    let (jobs, got) = start(&sh);
    let mut rng = Rng(seed);
    let mut last_r = 0;
    let mut last_p = 0;
    let mut rounds = 0;
    for id in 1..=20_000i64 {
        if rng.below(3) == 0 {
            push_p(&jobs, &sh, id);
            last_p = id;
        } else {
            push_r(&jobs, &sh, id);
            last_r = id;
        }
        spin(rng.below(120));
        // ときどき静かになるのを待つ（そのときの最後の依頼が届くか）
        if rng.below(20) == 0 {
            rounds += 1;
            let (lr, lp) = (last_r, last_p);
            assert!(
                wait_until(Duration::from_secs(2), || {
                    got.rerank.lock().unwrap().last().is_some_and(|x| x.0 == lr)
                        && (lp < lr || got.predict.lock().unwrap().last().is_some_and(|x| x.0 == lp))
                }),
                "id {lr} が届かない"
            );
        }
    }
    let lr = last_r;
    assert!(wait_until(Duration::from_secs(2), || got.rerank.lock().unwrap().last().is_some_and(|x| x.0 == lr)), "最後の並べ替え {lr} が届かない");
    // 最後の予測は、その後に並べ替えが来ていなければ届く
    if last_p > last_r {
        let lp = last_p;
        assert!(wait_until(Duration::from_secs(2), || got.predict.lock().unwrap().last().is_some_and(|x| x.0 == lp)), "最後の予測 {lp} が届かない");
    }
    assert_eq!(sh.stale_completed.load(Ordering::SeqCst), 0, "最新でない仕事が走り切った");
    // 届いた答えは、走り切った仕事の答えそのもの（逆の順）
    for (_, v) in got.rerank.lock().unwrap().iter() {
        assert_eq!(v, &vec![u16s("B"), u16s("A")]);
    }
    for (_, v) in got.predict.lock().unwrap().iter() {
        assert_eq!(v, &vec![u16s("Q"), u16s("P")]);
    }
    // 届いた id は増える一方（古い仕事が後から届かない）
    let r = got.rerank.lock().unwrap();
    assert!(r.windows(2).all(|w| w[0].0 < w[1].0));
    let s = jobs.stats();
    let (done, intr, disc) = (s.done.load(Ordering::SeqCst), sh.interrupted.load(Ordering::SeqCst), s.discarded.load(Ordering::SeqCst));
    eprintln!("走り切り {done}・中断 {intr}・捨て {disc}・静かな区切り {rounds}");
    assert!(intr > 0, "中断が一度も起きていない（試験が弱い）");
    assert!(done > 0);
    assert!(jobs.close(Duration::from_secs(1)));
    assert!(sh.dropped.load(Ordering::SeqCst), "作業のスレッドがモデルを落としていない");
}

/// (c): 手が空いているときに旗が上がっても（届ける途中に積んだ依頼の cancel など）、次の仕事は止まらない
#[test]
fn stray_cancel_while_idle_does_not_stop_next_job() {
    let sh = Arc::new(Shared { max_us: AtomicU64::new(500), ..Default::default() });
    *sh.seed.lock().unwrap() = 7;
    let (jobs, got) = start(&sh);
    push_r(&jobs, &sh, 1);
    assert!(wait_until(Duration::from_secs(2), || got.rerank.lock().unwrap().len() == 1));
    for id in 2..50 {
        *sh.flag.lock().unwrap() = true;
        push_r(&jobs, &sh, id);
        assert!(wait_until(Duration::from_secs(2), || got.rerank.lock().unwrap().last().is_some_and(|x| x.0 == id)), "{id} が届かない");
    }
    assert_eq!(sh.interrupted.load(Ordering::SeqCst), 0);
    assert!(jobs.close(Duration::from_secs(1)));
}

/// (d): 依頼を積み続けている最中に閉じても落ちない。閉じた後の依頼は捨てる。モデルは作業のスレッドが落とす
#[test]
fn close_during_storm() {
    for seed in 1..20u64 {
        let sh = Arc::new(Shared { max_us: AtomicU64::new(300), seed: Mutex::new(seed), ..Default::default() });
        let (jobs, _got) = start(&sh);
        let stop = Arc::new(AtomicBool::new(false));
        let t = {
            let (jobs, sh, stop) = (jobs.clone(), sh.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut id = 1;
                let mut rng = Rng(seed * 31 + 1);
                while !stop.load(Ordering::SeqCst) {
                    if rng.below(2) == 0 {
                        push_r(&jobs, &sh, id);
                    } else {
                        push_p(&jobs, &sh, id);
                    }
                    id += 1;
                    spin(rng.below(50));
                }
            })
        };
        std::thread::sleep(Duration::from_millis(seed % 5));
        assert!(jobs.close(Duration::from_secs(1)), "閉じるのを 1 秒で待てない");
        assert_eq!(sh.dropped.load(Ordering::SeqCst), sh.opened.load(Ordering::SeqCst), "開いたモデルを落としていない");
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert!(jobs.take().is_none(), "閉じた後に積まれた");
        assert!(jobs.close(Duration::from_secs(1)), "2 回目の close");
    }
}

/// (f): 届ける途中に出た依頼（deliver が出した依頼）も、また走って届く
#[test]
fn request_from_deliver_runs_again() {
    let sh = Arc::new(Shared::default());
    let (jobs, got) = start(&sh);
    got.again.store(2, Ordering::SeqCst);
    push_r(&jobs, &sh, 1);
    assert!(wait_until(Duration::from_secs(2), || got.rerank.lock().unwrap().iter().map(|x| x.0).collect::<Vec<_>>() == [1, 2]));
    assert!(jobs.close(Duration::from_secs(1)));
}

/// モデルが開けなければ、以後は積まない（R6）
#[test]
fn open_failure_disables_inbox() {
    let jobs = Arc::new(Jobs::new());
    let got = Arc::new(Got::default());
    let d: Arc<dyn Deliver> = got.clone();
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let cfg = WorkerConfig {
        log: {
            let log = log.clone();
            Arc::new(move |s| log.lock().unwrap().push(s.to_string()))
        },
        ..Default::default()
    };
    jobs.start(Box::new(|| Err("無い".into())), cfg, Arc::downgrade(&d)).unwrap();
    jobs.push_rerank(rerank(1));
    assert!(wait_until(Duration::from_secs(2), || !jobs.enabled()));
    jobs.push_rerank(rerank(2));
    assert!(jobs.take().is_none());
    assert!(jobs.close(Duration::from_secs(1)));
    assert_eq!(log.lock().unwrap().as_slice(), ["zenz を読めない: 無い"]);
}

// ---- (e): 本物の Host::on_line から入って Client に届く行まで ----

struct TestClient {
    id: u32,
    out: Mutex<Vec<String>>,
}

impl Client for TestClient {
    fn id(&self) -> u32 {
        self.id
    }
    fn send(&self, lines: Vec<String>) {
        self.out.lock().unwrap().extend(lines);
    }
}

fn settings(prediction: bool) -> EngineSettings {
    EngineSettings {
        full_width_symbols: true,
        live_conversion: true,
        candidate_count: 10,
        punctuation: u16s("、。"),
        pair_brackets: true,
        prediction,
        prediction_count: 5,
        emoji_shortcodes: true,
        emoji_prefix: b':' as u16,
        emoji_prefix_twice: false,
    }
}

fn host_with_worker(sh: &Arc<Shared>, correct: bool, prediction: bool) -> (Arc<Host>, Arc<Mutex<Vec<ImeCommand>>>) {
    let source = Arc::new(FakeSource::new(true));
    let engine = Engine::new(settings(prediction), Some(source.clone()), EmojiShortcodes::default_table());
    let host = Arc::new(Host::new(engine));
    let reqs: Arc<Mutex<Vec<ImeCommand>>> = Arc::default();
    {
        let reqs = reqs.clone();
        host.set_request_listener(Some(Box::new(move |c| reqs.lock().unwrap().push(c.clone()))));
    }
    let cfg = WorkerConfig { correct, source: Some(source), ..Default::default() };
    assert!(host.start_worker(opener(sh), cfg).unwrap());
    (host, reqs)
}

fn type_keys(host: &Host, c: &Arc<dyn Client>, lines: &[&str]) {
    for l in lines {
        host.on_line(c, l);
    }
}

const HELLO: [&str; 3] = ["hello\t1\t1235\tfake", "focus\t1", "field\tnormal\t\t"];
/// Ctrl+Space で日本語に、abcd、Space で変換（host-special の host-answer-latest と同じ）
const ABCD_SPACE: [&str; 12] = [
    "key\t1\td\t32\t0\t2\t0",
    "key\t2\tu\t32\t0\t2\t0",
    "key\t3\td\t65\t97\t0\t0",
    "key\t4\tu\t65\t0\t0\t0",
    "key\t5\td\t66\t98\t0\t0",
    "key\t6\tu\t66\t0\t0\t0",
    "key\t7\td\t67\t99\t0\t0",
    "key\t8\tu\t67\t0\t0\t0",
    "key\t9\td\t68\t100\t0\t0",
    "key\t10\tu\t68\t0\t0\t0",
    "key\t11\td\t32\t32\t0\t0",
    "key\t12\tu\t32\t0\t0\t0",
];

#[test]
fn host_end_to_end_rerank_reaches_client() {
    let sh = Arc::new(Shared::default());
    let (host, reqs) = host_with_worker(&sh, false, false);
    let tc = Arc::new(TestClient { id: 1, out: Mutex::new(vec![]) });
    let c: Arc<dyn Client> = tc.clone();
    type_keys(&host, &c, &HELLO);
    type_keys(&host, &c, &ABCD_SPACE);
    let sent = reqs.lock().unwrap().clone();
    let Some(ImeCommand::RequestRerank { id, .. }) =
        sent.iter().rev().find(|c| matches!(c, ImeCommand::RequestRerank { .. })).cloned()
    else {
        panic!("並べ替えの依頼が出ない: {sent:?}")
    };
    assert!(
        sent.iter().any(|c| matches!(c, ImeCommand::RequestRerank { sentence: true, .. })),
        "文全体の依頼が出ない: {sent:?}"
    );
    // 偽のモデルは上位を逆の順にする。答えは id 0 の compose で届く
    let want = "c\t0\tcompose\t".to_string();
    assert!(
        wait_until(Duration::from_secs(2), || tc.out.lock().unwrap().iter().any(|l| l.starts_with(&want))),
        "id {id} の答えが届かない: {:?}",
        tc.out.lock().unwrap()
    );
    let out = tc.out.lock().unwrap().clone();
    let at = out.iter().position(|l| l.starts_with(&want)).unwrap();
    assert!(out[at..].iter().any(|l| l == "done\t0\t0"), "id 0 の行が done で終わらない");
    assert_eq!(sh.verify_calls.load(Ordering::SeqCst), 0);
    assert!(host.close());
}

#[test]
fn host_end_to_end_correct_mode_uses_sentence_and_predictions_arrive() {
    let sh = Arc::new(Shared::default());
    let (host, reqs) = host_with_worker(&sh, true, true);
    let tc = Arc::new(TestClient { id: 1, out: Mutex::new(vec![]) });
    let c: Arc<dyn Client> = tc.clone();
    type_keys(&host, &c, &HELLO);
    // abcd まで（入力中。予測の依頼が出る）
    type_keys(&host, &c, &ABCD_SPACE[..10]);
    let pred_id = reqs.lock().unwrap().iter().rev().find_map(|c| match c {
        ImeCommand::RequestPredictionRank { id, items, .. } if items.len() >= 2 => Some(*id),
        _ => None,
    });
    let Some(pred_id) = pred_id else { panic!("予測の依頼が出ない: {:?}", reqs.lock().unwrap()) };
    assert!(wait_until(Duration::from_secs(2), || jobs_idle(&host)), "予測 {pred_id} が終わらない");
    // 文全体の依頼は確かめて直す（verify を呼ぶ）。文節の依頼は呼ばない
    type_keys(&host, &c, &ABCD_SPACE[10..]);
    assert!(wait_until(Duration::from_secs(2), || sh.verify_calls.load(Ordering::SeqCst) > 0), "確かめて直すが走らない");
    let done = || host.jobs().stats().done.load(Ordering::SeqCst);
    assert!(wait_until(Duration::from_secs(2), || done() >= 2), "走り切った仕事 {}", done());
    assert!(host.close());
}

fn jobs_idle(host: &Host) -> bool {
    let s = host.jobs().stats();
    s.done.load(Ordering::SeqCst) + s.empty.load(Ordering::SeqCst) >= 1
}

/// Host を落とすと作業のスレッドも終わる（輪になっていない）
#[test]
fn dropping_host_stops_worker() {
    let sh = Arc::new(Shared { max_us: AtomicU64::new(100), ..Default::default() });
    let (host, _) = host_with_worker(&sh, false, false);
    let jobs = host.jobs().clone();
    let tc = Arc::new(TestClient { id: 1, out: Mutex::new(vec![]) });
    let c: Arc<dyn Client> = tc;
    type_keys(&host, &c, &HELLO);
    type_keys(&host, &c, &ABCD_SPACE);
    drop(c);
    drop(host);
    assert!(jobs.close(Duration::from_secs(1)));
    assert_eq!(sh.dropped.load(Ordering::SeqCst), sh.opened.load(Ordering::SeqCst));
}
