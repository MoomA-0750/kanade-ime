#![allow(dead_code)]
use kanade_voice::signal::Part;
use serde_json::Value;
use std::path::PathBuf;

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// testdata/voice の見本の行。無ければ失敗
pub fn lines(name: &str) -> Vec<Value> {
    let p = repo().join("testdata/voice").join(name);
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("見本が無い: {} ({e})", p.display()));
    let v: Vec<Value> = text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).expect("JSON")).collect();
    assert!(!v.is_empty(), "{name} が空");
    v
}

/// eval/voice-sample-ja.wav（16kHz・16bit モノラル）
pub fn wav_sample() -> Vec<f32> {
    let b = std::fs::read(repo().join("eval/voice-sample-ja.wav")).expect("wav");
    assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 16000);
    let mut at = 12;
    while &b[at..at + 4] != b"data" {
        at += 8 + u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
    }
    let n = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize / 2;
    (0..n).map(|i| i16::from_le_bytes([b[at + 8 + i * 2], b[at + 9 + i * 2]]) as f32 / 32768.0).collect()
}

/// 音の指定（gen の列。`["wav"]` は見本の wav）から音を作る
pub fn audio(parts: &Value) -> Vec<f32> {
    let mut out = Vec::new();
    for p in parts.as_array().unwrap() {
        let a = p.as_array().unwrap();
        match a[0].as_str().unwrap() {
            "wav" => out.extend(wav_sample()),
            "noise" => out.extend(kanade_voice::signal::noise(a[1].as_i64().unwrap() as i32, a[2].as_i64().unwrap() as i32)),
            "tone" => out.extend(kanade_voice::signal::tone(a[1].as_i64().unwrap() as i32, a[2].as_i64().unwrap() as i32)),
            k => panic!("知らない音 {k}"),
        }
    }
    out
}

pub fn part(p: &Value) -> Part {
    let a = p.as_array().unwrap();
    let (x, y) = (a[1].as_i64().unwrap() as i32, a[2].as_i64().unwrap() as i32);
    match a[0].as_str().unwrap() {
        "noise" => Part::Noise { ms: x, seed: y },
        "tone" => Part::Tone { ms: x, peak16: y },
        k => panic!("{k}"),
    }
}

/// Java の `java.util.Random`（試験の音を Kotlin と同じにする）
pub struct JavaRandom(i64);

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        JavaRandom((seed ^ 0x5DEECE66D) & ((1 << 48) - 1))
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as i32
    }

    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }
}
