//! 宿題 (5): sherpa-onnx 1.13.8 の C API（共有ライブラリ）を libloading で開き、ReazonSpeech で wav を文字にする試し。
//!
//! ```text
//! kanade-tool sherpa-probe <libsherpa-onnx-c-api> <reazon のフォルダ> <wav>…
//! ```
//!
//! `SherpaOnnxOfflineRecognizerConfig` は入れ子の大きな C の構造体なので、版を固定した上で、
//! 0 で埋めた 608 バイトに要る欄だけを決まった位置へ書く（位置は 1.13.8 の c-api.h を gcc の offsetof で測った値）。
//! 版が違うと大きさが変わるので、ここでは作れない（3b の本実装は bindgen か欄の全写しにする）。
//! 認識の手順は Kotlin の `ReazonPartial` と同じ（前後 0.5 秒の無音・4 スレッド・greedy_search・特徴 80 次元）。

use libloading::{Library, Symbol};
use std::ffi::{c_char, c_void, CStr, CString};
use std::time::Instant;

const CONFIG_SIZE: usize = 608;
const OFF_SAMPLE_RATE: usize = 0;
const OFF_FEATURE_DIM: usize = 4;
const OFF_ENCODER: usize = 8;
const OFF_DECODER: usize = 16;
const OFF_JOINER: usize = 24;
const OFF_TOKENS: usize = 104;
const OFF_NUM_THREADS: usize = 112;
const OFF_MODEL_TYPE: usize = 128;
const OFF_DECODING: usize = 528;
const PAD: usize = 8000;

#[repr(C, align(8))]
struct Config([u8; CONFIG_SIZE]);

fn put_ptr(c: &mut Config, off: usize, p: *const c_char) {
    c.0[off..off + 8].copy_from_slice(&(p as usize).to_ne_bytes());
}
fn put_i32(c: &mut Config, off: usize, v: i32) {
    c.0[off..off + 4].copy_from_slice(&v.to_ne_bytes());
}

fn read_wav(path: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if b.len() < 44 || &b[0..4] != b"RIFF" {
        return Err(format!("{path}: wav ではない"));
    }
    Ok(b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
}

pub fn run(args: &[String]) -> Result<bool, String> {
    let (lib, dir, wavs) = match args {
        [lib, dir, wavs @ ..] if !wavs.is_empty() => (lib, dir, wavs),
        _ => return Err("使い方: kanade-tool sherpa-probe <libsherpa-onnx-c-api> <reazon のフォルダ> <wav>…".into()),
    };
    let t0 = Instant::now();
    // SAFETY: 版を固定した共有ライブラリの C API を、c-api.h の宣言どおりの型で呼ぶ
    unsafe {
        let lib = Library::new(lib).map_err(|e| format!("開けない: {e}"))?;
        let create: Symbol<unsafe extern "C" fn(*const c_void) -> *const c_void> =
            lib.get(b"SherpaOnnxCreateOfflineRecognizer\0").map_err(|e| e.to_string())?;
        let destroy: Symbol<unsafe extern "C" fn(*const c_void)> = lib.get(b"SherpaOnnxDestroyOfflineRecognizer\0").map_err(|e| e.to_string())?;
        let new_stream: Symbol<unsafe extern "C" fn(*const c_void) -> *const c_void> = lib.get(b"SherpaOnnxCreateOfflineStream\0").map_err(|e| e.to_string())?;
        let del_stream: Symbol<unsafe extern "C" fn(*const c_void)> = lib.get(b"SherpaOnnxDestroyOfflineStream\0").map_err(|e| e.to_string())?;
        let accept: Symbol<unsafe extern "C" fn(*const c_void, i32, *const f32, i32)> = lib.get(b"SherpaOnnxAcceptWaveformOffline\0").map_err(|e| e.to_string())?;
        let decode: Symbol<unsafe extern "C" fn(*const c_void, *const c_void)> = lib.get(b"SherpaOnnxDecodeOfflineStream\0").map_err(|e| e.to_string())?;
        let json: Symbol<unsafe extern "C" fn(*const c_void) -> *const c_char> = lib.get(b"SherpaOnnxGetOfflineStreamResultAsJson\0").map_err(|e| e.to_string())?;
        let free_json: Symbol<unsafe extern "C" fn(*const c_char)> = lib.get(b"SherpaOnnxDestroyOfflineStreamResultJson\0").map_err(|e| e.to_string())?;

        let path = |n: &str| CString::new(format!("{dir}/{n}")).unwrap();
        let (enc, dec, joi, tok) = (
            path("encoder-epoch-35-avg-1.int8.onnx"),
            path("decoder-epoch-35-avg-1.int8.onnx"),
            path("joiner-epoch-35-avg-1.int8.onnx"),
            path("tokens.txt"),
        );
        let (mtype, method) = (CString::new("transducer").unwrap(), CString::new("greedy_search").unwrap());
        let mut c = Config([0; CONFIG_SIZE]);
        put_i32(&mut c, OFF_SAMPLE_RATE, 16000);
        put_i32(&mut c, OFF_FEATURE_DIM, 80);
        put_ptr(&mut c, OFF_ENCODER, enc.as_ptr());
        put_ptr(&mut c, OFF_DECODER, dec.as_ptr());
        put_ptr(&mut c, OFF_JOINER, joi.as_ptr());
        put_ptr(&mut c, OFF_TOKENS, tok.as_ptr());
        put_i32(&mut c, OFF_NUM_THREADS, 4);
        put_ptr(&mut c, OFF_MODEL_TYPE, mtype.as_ptr());
        put_ptr(&mut c, OFF_DECODING, method.as_ptr());
        let rec = create(c.0.as_ptr() as *const c_void);
        if rec.is_null() {
            return Err("認識器を作れなかった（構造体の大きさ・モデルの場所を確かめる）".into());
        }
        println!("読み込み {}ms", t0.elapsed().as_millis());
        for w in wavs {
            let pcm = read_wav(w)?;
            let mut padded = vec![0f32; pcm.len() + 2 * PAD];
            padded[PAD..PAD + pcm.len()].copy_from_slice(&pcm);
            let started = Instant::now();
            let s = new_stream(rec);
            accept(s, 16000, padded.as_ptr(), padded.len() as i32);
            decode(rec, s);
            let j = json(s);
            let raw = CStr::from_ptr(j).to_string_lossy().into_owned();
            free_json(j);
            del_stream(s);
            let text = serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .and_then(|v| v.get("text").and_then(|t| t.as_str().map(|t| t.trim().to_string())))
                .unwrap_or_default();
            println!("{w}: {text} ({}ms)", started.elapsed().as_millis());
        }
        destroy(rec);
    }
    Ok(true)
}
