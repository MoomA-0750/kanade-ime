//! 共通試験の host の層（docs/GOLDEN.md「ステップ（host の層）」「答えのステップ」）を Rust の `Host` で流す。
//! `send` の行をそのまま `Host::on_line` に流し、全つなぎに届いた行を `out`、エンジンが出した依頼を `req`、
//! 入力の記録を取る場面は出来事を `log` と比べる。答えのステップは `deliver_*` を直に呼ぶ（世代の確かめは通らない）。
//! Kotlin の `FakeDll`・`KeyScript` は写さない

use crate::golden::{event_json, new_engine, settings_of, Outcome};
use kanade_engine::{ImeCommand, InputEvent};
use kanade_host::{Client, Host, KeyStyle, WinToggle};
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

pub(crate) fn run_scene(file: &str, j: &Value) -> Outcome {
    let id = j["id"].as_str().unwrap_or("?");
    if j["dict"]["kind"] != "fake" {
        return Outcome::Unsupported(format!("host の層の辞書 {}", j["dict"]["kind"]));
    }
    // 音声の場面（`voice` 欄）は動きを変える欄なので、音声に対応するまで（3b の手順 3）は未対応に数える
    if !j["voice"].is_null() {
        return Outcome::Unsupported("音声の場面（voice 欄）".into());
    }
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
        now.store(s["t"].as_i64().unwrap_or(0), Ordering::SeqCst);
        if let Some(op) = s["op"].as_str() {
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
    }
    Outcome::Match { steps: steps.len(), allowed: false }
}
