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
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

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
    let host = Host::with_clock(engine, clock);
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
        } else {
            let cid = s["client"].as_u64().unwrap_or(1) as u32;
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
        let got_out = json!(out.lock().unwrap().clone());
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
