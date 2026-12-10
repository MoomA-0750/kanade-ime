//! 共通試験の host の層（docs/GOLDEN.md「ステップ（host の層）」「答えのステップ」）を Rust の `Host` で流す。
//! `send` の行をそのまま `Host::on_line` に流し、全つなぎに届いた行を `out`、エンジンが出した依頼を `req`、
//! 入力の記録を取る場面は出来事を `log` と比べる。答えのステップは `deliver_*` を直に呼ぶ（世代の確かめは通らない）。
//! Kotlin の `FakeDll`・`KeyScript` は写さない。
//! 音声の場面（`voice` 欄。`host-voice.jsonl`）は Kotlin の `GoldenVoice.Fake` と同じ偽の録音・認識・予約を付けて流し、
//! 答えは op（`audio`・`partial`・`recognized`・`holdText`・`advance`・`mic`）が `Host::voice_event` で後から届ける。
//! 音声の無い場面のうち F12 と `voice` の行を含まないものは、何も答えない偽の音声を付けてもう一度流し、同じことを確かめる

use crate::golden::{event_json, new_engine, settings_of, Outcome};
use kanade_engine::{ImeCommand, InputEvent};
use kanade_host::{Client, Host, KeyStyle, WinToggle};
use kanade_voice::signal::{self, Part};
use kanade_voice::{Scheduler, VoiceEvent, VoiceService};
use kanade_text::{u16s, U16String};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

static SOCKET_MODE: AtomicBool = AtomicBool::new(false);

/// true なら、host の層の場面を本物の AF_UNIX のソケット越しに流す（kanade-server の `SocketServer`。`golden check --socket`）
pub fn set_socket_mode(on: bool) {
    SOCKET_MODE.store(on, Ordering::SeqCst);
}

/// 場面ごとにソケットのサーバーを立て、つなぎごとに 1 本のソケットで流す。返事は、記録の `out` の行数が届くまで待つ
/// （終わった後に余分な行が来ないかを少し待つ）。複数のつなぎに分かれて届いた行は順が決まらないので、並べ替えて比べる
struct SocketWire {
    dir: std::path::PathBuf,
    _server: kanade_server::socket::SocketServer,
    path: std::path::PathBuf,
    conns: HashMap<u32, (kanade_server::socket::UnixStream, std::sync::mpsc::Receiver<String>)>,
    multi: bool,
}

impl Drop for SocketWire {
    fn drop(&mut self) {
        self.conns.clear();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl SocketWire {
    fn new(host: Arc<Host>, tag: &str) -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("kanade-gsock-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("e.sock");
        let server = kanade_server::socket::SocketServer::new(path.clone(), host, Arc::new(|_| {}));
        if !server.start().map_err(|e| e.to_string())? {
            return Err("ソケットが使用中".into());
        }
        Ok(SocketWire { dir, _server: server, path, conns: HashMap::new(), multi: false })
    }

    fn step(&mut self, cid: u32, lines: &[&str], expect: usize) -> Result<Vec<String>, String> {
        use std::io::{Read, Write};
        if !self.conns.contains_key(&cid) {
            let stream = kanade_server::socket::UnixStream::connect(&self.path).map_err(|e| e.to_string())?;
            let mut rd = stream.try_clone().map_err(|e| e.to_string())?;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut lr = kanade_host::protocol::LineReader::new();
                let mut buf = [0u8; 4096];
                while let Ok(n) = rd.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    for l in lr.push(&buf[..n]) {
                        if tx.send(l).is_err() {
                            return;
                        }
                    }
                }
            });
            self.conns.insert(cid, (stream, rx));
        }
        let (stream, _) = self.conns.get_mut(&cid).unwrap();
        for l in lines {
            stream.write_all(l.as_bytes()).and_then(|_| stream.write_all(b"\n")).map_err(|e| e.to_string())?;
        }
        self.wait(expect)
    }

    /// 期待の行数が届くまで待って、全つなぎの行を集める
    fn wait(&mut self, expect: usize) -> Result<Vec<String>, String> {
        let mut got: Vec<(u32, String)> = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut quiet_since = std::time::Instant::now();
        loop {
            let mut any = false;
            for (id, (_, rx)) in &self.conns {
                while let Ok(l) = rx.try_recv() {
                    got.push((*id, l));
                    any = true;
                }
            }
            let now = std::time::Instant::now();
            if any {
                quiet_since = now;
            }
            // 期待の行数が来てから 5ms 静かならよい（期待が 0 なら 5ms だけ待つ）
            if got.len() >= expect && now.duration_since(quiet_since) >= std::time::Duration::from_millis(5) {
                break;
            }
            if now > deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(300));
        }
        let from: std::collections::BTreeSet<u32> = got.iter().map(|(i, _)| *i).collect();
        if from.len() > 1 {
            self.multi = true;
            let mut v: Vec<String> = got.into_iter().map(|(_, l)| l).collect();
            v.sort();
            return Ok(v);
        }
        Ok(got.into_iter().map(|(_, l)| l).collect())
    }
}

/// 全つなぎに届いた行を 1 つの並びに集める（Kotlin の `Golden.Run.out` と同じ）
struct TestClient {
    id: u32,
    out: Arc<Mutex<Vec<String>>>,
}

impl Client for TestClient {
    fn id(&self) -> u32 {
        self.id
    }
    fn send(&self, lines: Vec<String>) {
        self.out.lock().unwrap().extend(lines);
    }
}

fn st(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

fn request_json(c: &ImeCommand) -> Option<Value> {
    Some(match c {
        ImeCommand::RequestRerank { id, left_context, reading, candidates, right_context, .. } => json!({
            "kind":"rerank","id":id,"left":st(left_context),"reading":st(reading),
            "candidates":candidates.iter().map(|c| st(c)).collect::<Vec<_>>(),"right":st(right_context)}),
        ImeCommand::RequestPredictionRank { id, left_context, items } => json!({
            "kind":"predRank","id":id,"left":st(left_context),
            "items":items.iter().map(|(r, s)| vec![st(r), st(s)]).collect::<Vec<_>>()}),
        _ => return None,
    })
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 600 {
        format!("{}…", s.chars().take(600).collect::<String>())
    } else {
        s
    }
}

fn strs(v: &Value) -> Result<Vec<U16String>, String> {
    v.as_array()
        .ok_or_else(|| format!("配列でない: {v}"))?
        .iter()
        .map(|x| x.as_str().map(u16s).ok_or_else(|| format!("文字列でない: {x}")))
        .collect()
}

// ---- 偽の音声（Kotlin の `GoldenVoice.Fake`）。自分で通し番号を数えて `svc` に書く ----

#[derive(Default)]
struct Fake {
    svc: Vec<String>,
    earcons: Vec<String>,
    mic_fails: bool,
    start_count: u32,
    last_start: u32,
    /// start の k → VoiceSession の録音の回
    recs: HashMap<u32, u32>,
    /// stop の k → 録音の回
    holds: HashMap<u32, u32>,
    recognize_count: u32,
    /// recognize の n → 区切りの番号
    waiting: HashMap<u32, u32>,
    schedule_count: u32,
    /// (m, 期限, 予約の番号)
    timers: Vec<(u32, i64, u64)>,
}

type SharedFake = Arc<Mutex<Fake>>;

fn lang(english: bool) -> &'static str {
    if english {
        "en"
    } else {
        "ja"
    }
}

struct FakeService(SharedFake);

impl VoiceService for FakeService {
    fn start(&mut self, english: bool, rec: u32) -> bool {
        let mut f = self.0.lock().unwrap();
        f.start_count += 1;
        let k = f.start_count;
        f.last_start = k;
        if f.mic_fails {
            f.svc.push(format!("start {} #{k} fail", lang(english)));
            return false;
        }
        f.svc.push(format!("start {} #{k}", lang(english)));
        f.recs.insert(k, rec);
        true
    }
    fn stop(&mut self, rec: u32) {
        let mut f = self.0.lock().unwrap();
        let k = f.last_start;
        f.svc.push(format!("stop #{k}"));
        f.holds.insert(k, rec);
    }
    fn cancel(&mut self) {
        self.0.lock().unwrap().svc.push("cancel".into());
    }
    fn halt(&mut self) {
        self.0.lock().unwrap().svc.push("halt".into());
    }
    fn trim(&mut self, keep: usize) {
        self.0.lock().unwrap().svc.push(format!("trim {keep}"));
    }
    fn recognize(&mut self, seq: u32, pcm: Vec<f32>, english: bool) {
        let mut f = self.0.lock().unwrap();
        let n = f.recognize_count;
        f.recognize_count += 1;
        f.svc.push(format!("recognize #{n} {} {} fnv={}", lang(english), pcm.len(), signal::fnv(&pcm)));
        f.waiting.insert(n, seq);
    }
    fn model_name(&self, english: bool) -> String {
        format!("fake-{}", lang(english))
    }
}

struct FakeScheduler(SharedFake, Arc<AtomicI64>);

impl Scheduler for FakeScheduler {
    fn schedule(&mut self, ms: i64, token: u64) {
        let mut f = self.0.lock().unwrap();
        f.schedule_count += 1;
        let m = f.schedule_count;
        f.svc.push(format!("schedule {ms} #{m}"));
        let due = self.1.load(Ordering::SeqCst) + ms;
        f.timers.push((m, due, token));
    }
    fn cancel(&mut self, token: u64) {
        let mut f = self.0.lock().unwrap();
        if let Some(i) = f.timers.iter().position(|t| t.2 == token) {
            let (m, _, _) = f.timers.remove(i);
            f.svc.push(format!("unschedule #{m}"));
        }
    }
}

fn parts(v: &Value) -> Result<Vec<Part>, String> {
    let a = v.as_array().ok_or("gen が配列でない")?;
    a.iter()
        .map(|p| {
            let n = |i: usize| p[i].as_i64().map(|x| x as i32).ok_or_else(|| format!("gen の数: {p}"));
            match p[0].as_str() {
                Some("noise") => Ok(Part::Noise { ms: n(1)?, seed: n(2)? }),
                Some("tone") => Ok(Part::Tone { ms: n(1)?, peak16: n(2)? }),
                _ => Err(format!("知らない gen: {p}")),
            }
        })
        .collect()
}

/// 音声の op を 1 つ流す。偽物の錠を持ったまま host を呼ばない（host の錠 → 偽物の錠 の順だけにする）
fn apply_voice(host: &Host, fake: &SharedFake, now: &AtomicI64, s: &Value) -> Result<(), String> {
    let op = s["op"].as_str().unwrap_or("");
    let k_of = |f: &Fake| s["rec"].as_u64().map_or(f.last_start, |k| k as u32);
    let text = s["text"].as_str().map(String::from);
    match op {
        "audio" => {
            let rec = {
                let f = fake.lock().unwrap();
                f.recs.get(&k_of(&f)).copied()
            };
            let Some(rec) = rec else { return Ok(()) };
            let pcm = signal::gen(&parts(&s["gen"])?);
            let chunk = s["chunk"].as_u64().ok_or("chunk が無い")? as usize;
            if chunk == 0 {
                return Err("chunk が 0".into());
            }
            for c in pcm.chunks(chunk) {
                host.voice_event(VoiceEvent::Audio { rec, chunk: c.to_vec() });
            }
        }
        "partial" => {
            let rec = {
                let f = fake.lock().unwrap();
                f.recs.get(&k_of(&f)).copied()
            };
            if let Some(rec) = rec {
                host.voice_event(VoiceEvent::Partial { rec, text: text.ok_or("partial の text が無い")? });
            }
        }
        "recognized" => {
            let n = s["seq"].as_u64().ok_or("seq が無い")? as u32;
            let seq = fake.lock().unwrap().waiting.remove(&n).ok_or_else(|| format!("出していない（または答えた）認識: #{n}"))?;
            host.voice_event(VoiceEvent::Segment { seq, text });
        }
        "holdText" => {
            let k = s["stop"].as_u64().ok_or("stop が無い")? as u32;
            let rec = fake.lock().unwrap().holds.remove(&k).ok_or_else(|| format!("出していない（または答えた）stop: #{k}"))?;
            host.voice_event(VoiceEvent::HoldText { rec, text });
        }
        "mic" => fake.lock().unwrap().mic_fails = !s["ok"].as_bool().ok_or("ok が無い")?,
        "advance" => loop {
            let t = now.load(Ordering::SeqCst);
            let next = {
                let mut f = fake.lock().unwrap();
                let best = f.timers.iter().enumerate().filter(|(_, x)| x.1 <= t).min_by_key(|(_, x)| (x.1, x.0)).map(|(i, _)| i);
                best.map(|i| f.timers.remove(i).2)
            };
            let Some(token) = next else { break };
            host.voice_event(VoiceEvent::Timer { token });
        },
        other => return Err(format!("知らない音声の op {other}")),
    }
    Ok(())
}

const VOICE_OPS: [&str; 6] = ["audio", "partial", "recognized", "holdText", "advance", "mic"];

/// F12（vk 123）か `voice` の行を送る場面か（何も答えない偽の音声を付けて流し直せない）
fn touches_voice(j: &Value) -> bool {
    j["steps"].as_array().is_some_and(|steps| {
        steps.iter().any(|s| {
            s["send"].as_array().is_some_and(|a| {
                a.iter().filter_map(Value::as_str).any(|l| l.starts_with("voice\t") || l.split('\t').nth(3) == Some("123"))
            })
        })
    })
}

pub(crate) fn run_scene(file: &str, j: &Value) -> Outcome {
    let first = run_scene_with(file, j, false);
    // 音声の無い場面: 何も答えない偽の音声を付けても、out・req・log が同じ（本番の経路を守る。GOLDEN.md）
    if matches!(first, Outcome::Match { .. }) && j["voice"].is_null() && !touches_voice(j) {
        if let Outcome::Differ { steps, diff } = run_scene_with(file, j, true) {
            return Outcome::Differ { steps, diff: format!("（何も答えない偽の音声つき）{diff}") };
        }
    }
    first
}

fn run_scene_with(file: &str, j: &Value, idle_voice: bool) -> Outcome {
    let id = j["id"].as_str().unwrap_or("?");
    if j["dict"]["kind"] != "fake" {
        return Outcome::Unsupported(format!("host の層の辞書 {}", j["dict"]["kind"]));
    }
    let voice = &j["voice"];
    let has_voice = !voice.is_null();
    let engine = match new_engine(j) {
        Ok(e) => e,
        Err(o) => return o,
    };
    let Some(steps) = j["steps"].as_array() else {
        return Outcome::Unsupported("steps が無い".into());
    };
    let bad = |e: String| Outcome::Unsupported(e);
    let h = &j["host"];
    let Some(style) = h["keyStyle"].as_str().and_then(KeyStyle::parse) else {
        return bad(format!("keyStyle {}", h["keyStyle"]));
    };
    let toggles: Option<Vec<WinToggle>> =
        h["toggles"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().and_then(WinToggle::parse)).collect());
    let Some(mut toggles) = toggles else { return bad("toggles".into()) };
    toggles.sort();
    // 記録の道具が使う欄の確かめ（settings は new_engine が読み済み）
    if let Err(e) = settings_of(&j["settings"]) {
        return bad(e);
    }

    let now = Arc::new(AtomicI64::new(0));
    let clock = {
        let now = now.clone();
        Arc::new(move || now.load(Ordering::SeqCst))
    };
    let host_arc = Arc::new(Host::with_clock(engine, clock));
    let host = &*host_arc;
    host.set_key_style(style);
    host.set_start_mode(h["startMode"].as_str().unwrap_or("LAST"));
    host.set_toggles(toggles);
    host.set_app_rules(kanade_engine::parse_app_rules(h["appRules"].as_str().unwrap_or("")));
    let fake: SharedFake = Arc::default();
    if has_voice || idle_voice {
        host.set_voice(Box::new(FakeService(fake.clone())), Box::new(FakeScheduler(fake.clone(), now.clone())));
        let f = fake.clone();
        host.set_earcon_sink(Some(Arc::new(move |k: kanade_voice::earcon::Kind| f.lock().unwrap().earcons.push(k.name().to_uppercase()))));
    }
    if has_voice {
        let (Some(ui), Some(commands), Some(idle)) = (voice["ui"].as_str(), voice["commands"].as_bool(), voice["idleSeconds"].as_i64()) else {
            return bad(format!("voice 欄 {voice}"));
        };
        host.set_voice_commands(commands);
        host.set_continuous_idle_seconds(idle as i32);
        host.set_voice_ui_english(ui == "en");
    }

    let out: Arc<Mutex<Vec<String>>> = Arc::default();
    let reqs: Arc<Mutex<Vec<Value>>> = Arc::default();
    let events: Arc<Mutex<Vec<InputEvent>>> = Arc::default();
    {
        let reqs = reqs.clone();
        host.set_request_listener(Some(Box::new(move |c| {
            if let Some(v) = request_json(c) {
                reqs.lock().unwrap().push(v);
            }
        })));
    }
    let record = j["record"].as_bool().unwrap_or(false);
    if record {
        let events = events.clone();
        host.set_log_sink(Some(Box::new(move |ev| events.lock().unwrap().extend(ev))));
        host.locked(|s| s.set_recording(true));
    }

    let mut clients: HashMap<u32, Arc<dyn Client>> = HashMap::new();
    let mut wire = if SOCKET_MODE.load(Ordering::SeqCst) {
        match SocketWire::new(host_arc.clone(), &format!("{file}-{id}").replace(['/', '.'], "_")) {
            Ok(w) => Some(w),
            Err(e) => return bad(format!("ソケット: {e}")),
        }
    } else {
        None
    };
    for (i, s) in steps.iter().enumerate() {
        out.lock().unwrap().clear();
        reqs.lock().unwrap().clear();
        events.lock().unwrap().clear();
        {
            let mut f = fake.lock().unwrap();
            f.svc.clear();
            f.earcons.clear();
        }
        now.store(s["t"].as_i64().unwrap_or(0), Ordering::SeqCst);
        let vop = s["op"].as_str().filter(|o| VOICE_OPS.contains(o));
        if let Some(op) = vop {
            if !has_voice {
                return bad(format!("ステップ {i}: voice 欄の無い場面の音声の op {op}"));
            }
            if let Err(e) = apply_voice(host, &fake, &now, s) {
                return Outcome::Differ { steps: i, diff: format!("{file} {id} ステップ {i}（{op}）: {e}") };
            }
            if let Some(w) = wire.as_mut() {
                match w.wait(s["out"].as_array().map_or(0, |a| a.len())) {
                    Ok(got) => *out.lock().unwrap() = got,
                    Err(e) => return bad(format!("ステップ {i}: {e}")),
                }
            }
        } else if let Some(op) = s["op"].as_str() {
            let (Some(aid), Ok(ranked)) = (s["id"].as_i64(), strs(&s["ranked"])) else {
                return bad(format!("ステップ {i}: 答えの形"));
            };
            match op {
                "rerank" => host.deliver_reranked(aid, ranked),
                "predRank" => host.deliver_predictions(aid, ranked),
                other => return bad(format!("知らない答え {other}")),
            }
            if let Some(w) = wire.as_mut() {
                match w.wait(s["out"].as_array().map_or(0, |a| a.len())) {
                    Ok(got) => *out.lock().unwrap() = got,
                    Err(e) => return bad(format!("ステップ {i}: {e}")),
                }
            }
        } else {
            let cid = s["client"].as_u64().unwrap_or(1) as u32;
            if let Some(w) = wire.as_mut() {
                let Some(send) = s["send"].as_array() else { return bad(format!("ステップ {i}: send が無い")) };
                let lines: Vec<&str> = send.iter().filter_map(|l| l.as_str()).collect();
                let expect = s["out"].as_array().map_or(0, |a| a.len());
                match w.step(cid, &lines, expect) {
                    Ok(got) => *out.lock().unwrap() = got,
                    Err(e) => return bad(format!("ステップ {i}: {e}")),
                }
            } else {
            let client = clients
                .entry(cid)
                .or_insert_with(|| Arc::new(TestClient { id: cid, out: out.clone() }))
                .clone();
            let Some(send) = s["send"].as_array() else { return bad(format!("ステップ {i}: send が無い")) };
            for l in send {
                let Some(l) = l.as_str() else { return bad(format!("ステップ {i}: send の要素")) };
                host.on_line(&client, l);
            }
            }
        }
        let got_out = if wire.as_ref().is_some_and(|w| w.multi) {
            // 複数のつなぎに分かれて届いたステップは、並べ替えた順で比べる（並べ替えは step の中で済み、記録のほうも同じ並べ方にする）
            let mut want: Vec<String> = s["out"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            want.sort();
            let got = out.lock().unwrap().clone();
            if got == want { s["out"].clone() } else { json!(got) }
        } else {
            json!(out.lock().unwrap().clone())
        };
        if let Some(w) = wire.as_mut() {
            w.multi = false;
        }
        let got_req = Value::Array(reqs.lock().unwrap().clone());
        let differ = |what: &str, want: &Value, got: &Value| Outcome::Differ {
            steps: i,
            diff: format!(
                "{file} {id} ステップ {i}（{}）の {what}\n    Kotlin: {}\n    Rust:   {}",
                if s["op"].is_string() { s["op"].to_string() } else { short(&s["send"]) },
                short(want),
                short(got)
            ),
        };
        if got_out != s["out"] {
            return differ("out", &s["out"], &got_out);
        }
        if got_req != s["req"] {
            return differ("req", &s["req"], &got_req);
        }
        if record {
            let got = Value::Array(events.lock().unwrap().iter().map(event_json).collect());
            if got != s["log"] {
                return differ("log", &s["log"], &got);
            }
        }
        // 何も答えない偽の音声の場面: 音声以外の操作で録音や効果音が始まらない
        if idle_voice {
            let f = fake.lock().unwrap();
            if !f.svc.is_empty() || !f.earcons.is_empty() {
                return differ("音声の無い場面の svc・earcons", &json!([]), &json!([f.svc, f.earcons]));
            }
        }
        if has_voice {
            let (svc, earcons) = {
                let f = fake.lock().unwrap();
                (json!(f.svc), json!(f.earcons))
            };
            if svc != s["svc"] {
                return differ("svc", &s["svc"], &svc);
            }
            if earcons != s["earcons"] {
                return differ("earcons", &s["earcons"], &earcons);
            }
        }
    }
    Outcome::Match { steps: steps.len(), allowed: false }
}
