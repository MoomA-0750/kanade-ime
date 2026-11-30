//! testdata/voice の見本（Kotlin が録ったもの）と全件一致することの確かめ。見本が無ければ失敗
mod common;
use common::*;
use kanade_voice::catalog::{self, VoiceFinal};
use kanade_voice::earcon;
use kanade_voice::fillers;
use kanade_voice::signal;
use kanade_voice::spoken::{default_text, SpokenPunctuation};
use kanade_voice::{ContinuousSegmenter, EndpointEvent, PauseSplitter, SegEvent, VoiceCommand, VoiceEndpointer};
use serde_json::Value;

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn endpointer() {
    let cases = lines("endpointer.jsonl");
    assert!(cases.len() >= 47);
    for (n, c) in cases.iter().enumerate() {
        let cfg = c["cfg"].as_array().unwrap();
        let mut e = VoiceEndpointer::new(cfg[0].as_i64().unwrap() as i32, cfg[1].as_i64().unwrap() as i32, cfg[2].as_i64().unwrap() as i32);
        let (mut out, mut speech) = (String::new(), String::new());
        for x in c["in"].as_array().unwrap() {
            let x = x.as_array().unwrap();
            out.push(match e.feed(x[0].as_f64().unwrap(), x[1].as_i64().unwrap() as i32) {
                Some(EndpointEvent::Start) => 'S',
                Some(EndpointEvent::End) => 'E',
                None => '.',
            });
            speech.push(if e.in_speech() { '1' } else { '0' });
        }
        assert_eq!(out, s(&c["out"]), "endpointer {} 行目の出来事", n + 1);
        assert_eq!(speech, s(&c["speech"]), "endpointer {} 行目の speech", n + 1);
    }
}

#[test]
fn segmenter() {
    let cases = lines("segmenter.jsonl");
    for (n, c) in cases.iter().enumerate() {
        let pcm = audio(&c["gen"]);
        let chunk = c["chunk"].as_u64().unwrap() as usize;
        let mut seg = ContinuousSegmenter::new(16_000, c["idleMs"].as_i64().unwrap());
        let (mut events, mut buffered) = (Vec::<Value>::new(), Vec::<Value>::new());
        let mut at = 0;
        while at < pcm.len() {
            let end = (at + chunk).min(pcm.len());
            for ev in seg.feed(&pcm[at..end]) {
                events.push(match ev {
                    SegEvent::Start => serde_json::json!(["start", end]),
                    SegEvent::Segment(p) => serde_json::json!(["seg", end, p.len(), signal::fnv(&p)]),
                    SegEvent::Idle => serde_json::json!(["idle", end]),
                });
            }
            buffered.push(seg.buffered_samples().into());
            at = end;
        }
        let flush = seg.flush().map(|p| serde_json::json!([p.len(), signal::fnv(&p)]));
        let tag = format!("segmenter {} 行目（{}・塊 {}）", n + 1, s(&c["audio"]), chunk);
        assert_eq!(Value::Array(events), c["events"], "{tag} events");
        assert_eq!(Value::Array(buffered), c["buffered"], "{tag} buffered");
        assert_eq!(flush.unwrap_or(Value::Null), c["flush"], "{tag} flush");
    }
}

#[test]
fn pauses() {
    for (n, c) in lines("pauses.jsonl").iter().enumerate() {
        let pcm = audio(&c["gen"]);
        if let Some(cand) = c.get("candidate") {
            assert_eq!(Value::Bool(VoiceCommand::is_candidate(&pcm, 16_000)), *cand, "pauses {} 行目 candidate", n + 1);
        } else {
            let spans = PauseSplitter::split(&pcm, 16_000, c["minPauseMs"].as_i64().unwrap() as i32, c["minSpeechMs"].as_i64().unwrap() as i32);
            let got: Vec<Value> = spans.iter().map(|x| serde_json::json!([x.start, x.end])).collect();
            assert_eq!(Value::Array(got), c["spans"], "pauses {} 行目（{}）", n + 1, s(&c["audio"]));
        }
    }
}

#[test]
fn commands() {
    let cases = lines("commands.jsonl");
    for (n, c) in cases.iter().enumerate() {
        let got = VoiceCommand::matching(s(&c["in"])).map(|x| x.name());
        assert_eq!(got, c["out"].as_str(), "commands {} 行目 {:?}", n + 1, c["in"]);
    }
}

#[test]
fn spoken() {
    let custom = "ばなな 🍌\n|ぱ P\n# コメント\nあいう \\n\n";
    let table = SpokenPunctuation::from_text(custom);
    let cases = lines("spoken.jsonl");
    assert!(cases.len() > 200);
    for (n, c) in cases.iter().enumerate() {
        let t = match s(&c["table"]) {
            "default" => SpokenPunctuation::default_table(),
            x => {
                assert_eq!(x, custom, "表の文面");
                &table
            }
        };
        let got = t.apply(s(&c["text"]), c["auto"].as_bool().unwrap());
        assert_eq!(got, s(&c["out"]), "spoken {} 行目 {:?}", n + 1, c["text"]);
    }
    // 既定の表の文面は 1 行ずつ「言い方 出力」（ひとつも読み落とさない）
    assert_eq!(SpokenPunctuation::parse(&default_text()).len(), default_text().lines().filter(|l| !l.starts_with('#')).count());
}

#[test]
fn fillers() {
    let cases = lines("fillers.jsonl");
    for (n, c) in cases.iter().enumerate() {
        assert_eq!(fillers::remove(s(&c["in"])), s(&c["out"]), "fillers {} 行目 {:?}", n + 1, c["in"]);
    }
}

#[test]
fn tidy() {
    for (n, c) in lines("tidy.jsonl").iter().enumerate() {
        assert_eq!(catalog::tidy(s(&c["in"])), s(&c["out"]), "tidy {} 行目 {:?}", n + 1, c["in"]);
    }
}

#[test]
fn silent_and_hallucination() {
    let mut named: Vec<(String, Vec<f32>)> = vec![("empty".into(), vec![]), ("zeros".into(), vec![0.0; 1600])];
    for seed in [1, 2, 3] {
        named.push((format!("noise-{seed}"), signal::noise(500, seed)));
    }
    for peak in [50, 100, 150, 200, 300, 400, 600, 650, 655, 656, 700, 1000, 6000, 32767] {
        named.push((format!("tone-{peak}"), signal::tone(500, peak)));
    }
    let mut nt = signal::noise(1000, 4);
    nt.extend(signal::tone(100, 700));
    nt.extend(signal::noise(1000, 5));
    named.push(("noise-then-tone".into(), nt));
    let mut spike = vec![0.0f32; 16000];
    spike[8000] = 0.5;
    named.push(("one-spike".into(), spike));
    named.push(("peak-just-below".into(), (0..16000).map(|i| if i % 2 == 0 { 0.0199 } else { 0.0 }).collect()));
    let mut at = vec![0.0f32; 16000];
    at[0] = 0.02;
    named.push(("peak-at".into(), at));
    named.push(("flat-rms".into(), vec![0.003; 16000]));
    named.push(("flat-below".into(), vec![0.0029; 16000]));
    let cases = lines("silent.jsonl");
    let mut audios = 0;
    let mut texts = Vec::new();
    for (n, c) in cases.iter().enumerate() {
        if let Some(name) = c.get("name") {
            let (_, pcm) = named.iter().find(|(k, _)| k == s(name)).unwrap_or_else(|| panic!("音 {name} を作っていない"));
            assert_eq!(pcm.len() as u64, c["len"].as_u64().unwrap(), "silent {} 行目 len", n + 1);
            assert_eq!(signal::fnv(pcm) as u64, c["fnv"].as_u64().unwrap(), "silent {} 行目 fnv（音の作り方が違う）", n + 1);
            assert_eq!(catalog::is_silent(pcm), c["silent"].as_bool().unwrap(), "silent {} 行目 {name}", n + 1);
            audios += 1;
        } else {
            assert_eq!(catalog::should_drop(s(&c["text"])), c["drop"].as_bool().unwrap(), "silent {} 行目 {:?}", n + 1, c["text"]);
            texts.push(s(&c["text"]).to_string());
        }
    }
    assert_eq!(audios, named.len());
    for h in catalog::HALLUCINATIONS {
        assert!(texts.iter().any(|t| t == h), "幻聴の表の {h} が見本に無い（表が違う）");
    }
}

#[test]
fn catalog_list() {
    let cases = lines("catalog.jsonl");
    let mut models = 0;
    for c in &cases {
        if let Some(id) = c.get("id") {
            let m = catalog::ALL[models];
            models += 1;
            assert_eq!(m.id, s(id));
            assert_eq!(m.path, s(&c["path"]));
            let files: Vec<&str> = c["files"].as_array().unwrap().iter().map(s).collect();
            assert_eq!(m.files, files.as_slice(), "{id} の files");
            assert_eq!(m.kind.name(), s(&c["kind"]));
            assert_eq!(m.english, c["english"].as_bool().unwrap());
            assert_eq!(m.japanese, c["japanese"].as_bool().unwrap());
        } else {
            let of = s(&c["of"]);
            let id = Some(of).filter(|x| !x.is_empty());
            // 見本は Linux で録った（Windows の既定は whisper-small）
            if !cfg!(windows) {
                assert_eq!(VoiceFinal::of(id).id, s(&c["out"]), "of {of}");
            }
            assert_eq!(VoiceFinal::english_of(id).id, s(&c["english"]), "english {of}");
        }
    }
    assert_eq!(models, catalog::ALL.len());
}

#[test]
fn signal_vectors() {
    for (n, c) in lines("signal.jsonl").iter().enumerate() {
        if let Some(path) = c.get("wav") {
            assert_eq!(s(path), "eval/voice-sample-ja.wav");
            let w = wav_sample();
            assert_eq!(w.len() as u64, c["len"].as_u64().unwrap());
            assert_eq!(signal::fnv(&w) as u64, c["fnv"].as_u64().unwrap());
            continue;
        }
        let parts: Vec<_> = c["gen"].as_array().unwrap().iter().map(part).collect();
        let pcm = signal::gen(&parts);
        assert_eq!(pcm.len() as u64, c["len"].as_u64().unwrap(), "signal {} 行目 len", n + 1);
        assert_eq!(signal::fnv(&pcm) as u64, c["fnv"].as_u64().unwrap(), "signal {} 行目 fnv", n + 1);
        let first: Vec<i64> = c["first"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
        let got: Vec<i64> = pcm.iter().take(first.len()).map(|v| (v * 32768.0) as i64).collect();
        assert_eq!(got, first, "signal {} 行目 first", n + 1);
    }
}

#[test]
fn earcons_within_one() {
    for kind in earcon::Kind::ALL {
        let p = repo().join(format!("testdata/voice/earcon-{}.s16", kind.name()));
        let b = std::fs::read(&p).unwrap_or_else(|e| panic!("見本が無い: {} ({e})", p.display()));
        let want: Vec<i16> = b.chunks(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect();
        let got = earcon::pcm(kind, 0.0);
        assert_eq!(got.len(), want.len(), "{kind:?} の長さ");
        let off = got.iter().zip(&want).filter(|(a, b)| a != b).count();
        let max = got.iter().zip(&want).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        eprintln!("{kind:?}: 標本 {} のうち違う {off}、最大の差 {max}", got.len());
        assert!(max <= 1, "{kind:?} の標本の差が 1 を超えた（最大 {max}）");
    }
}
