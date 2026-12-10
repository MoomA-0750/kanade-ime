//! 壊れたモデルの試し読み（modelguard.rs）: 子が落ちても・返らなくても・巨大な確保をしても親は誤りを受けるだけ、
//! 形の壊れたものは子を起こさずに誤り、結果を覚えて 2 回目は子を起こさない
use kanade_server::modelguard::{ModelGuard, ModelJob};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kanade-engine"))
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn tmp(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("kanade-guard-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn guard(dir: &std::path::Path) -> (ModelGuard, Arc<Mutex<Vec<String>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    (ModelGuard::new(Some(exe()), dir, Arc::new(move |s: &str| l.lock().unwrap().push(s.to_string()))), log)
}

#[test]
fn child_crash_hang_and_huge_alloc_are_errors() {
    let t = tmp("self");
    // 子の起動は、初めての実行ファイルだと Windows（Defender の走査）で数秒かかることがあるので、返らない子の確かめ以外は長めに待つ
    let (g, _) = guard(&t.0);
    let g = g.with_timeout(Duration::from_secs(60));
    g.check(&ModelJob::SelfTest("ok")).expect("ok の子");
    let e = g.check(&ModelJob::SelfTest("abort")).unwrap_err();
    assert!(e.contains("試し読みで失敗"), "{e}");
    let (short, _) = guard(&t.0);
    let e = short.with_timeout(Duration::from_secs(3)).check(&ModelJob::SelfTest("hang")).unwrap_err();
    assert!(e.contains("終わらない"), "{e}");
    let e = g.check(&ModelJob::SelfTest("alloc")).unwrap_err();
    if cfg!(any(target_os = "linux", windows)) {
        assert!(e.contains("確保できない"), "上限が効いていない: {e}");
    }
}

#[test]
fn broken_format_is_rejected_without_child_and_remembered() {
    let t = tmp("fmt");
    let model = t.0.join("zenz.gguf");
    std::fs::write(&model, b"GGUF\x03\x00\x00\x00garbage").unwrap();
    // ライブラリは無いが、形の検査で先に止まる（子を起こさない＝記録に試し読みが出ない）
    let lib = t.0.join("libkanade_zenz.so");
    std::fs::write(&lib, b"x").unwrap();
    let (g, log) = guard(&t.0);
    let job = ModelJob::Zenz { library: lib, model: model.clone() };
    let e = g.check(&job).unwrap_err();
    assert!(e.contains("形が壊れている"), "{e}");
    assert!(log.lock().unwrap().iter().all(|l| !l.contains("試し読み")));
    let e = g.check(&job).unwrap_err();
    assert!(e.contains("前に確かめて通らなかった"), "{e}");
    let book = std::fs::read_to_string(t.0.join("model-check.tsv")).unwrap();
    assert_eq!(book.lines().count(), 1);
    assert!(book.contains("\tng\t"));
    // ファイルを替えれば確かめ直す
    std::fs::write(&model, b"GGUF\x03\x00\x00\x00garbage!").unwrap();
    let e = g.check(&job).unwrap_err();
    assert!(e.contains("形が壊れている"), "{e}");
}

#[test]
fn without_exe_only_format_is_checked() {
    let t = tmp("noexe");
    let g = ModelGuard::new(None, &t.0, Arc::new(|_: &str| {}));
    assert!(g.check(&ModelJob::SelfTest("abort")).is_ok(), "子を起こさない");
    assert!(!t.0.join("model-check.tsv").exists());
}

/// 本物の sherpa で: 形の検査を通るが onnxruntime が例外を投げる（同じプロセスなら abort する）decoder を、子で止める。
/// `KANADE_SHERPA_LIB`・`KANADE_REAZON_DIR` があるときだけ（onnxruntime は LD_LIBRARY_PATH で）
#[test]
fn real_sherpa_crash_is_caught_in_child() {
    let (Ok(lib), Ok(dir)) = (std::env::var("KANADE_SHERPA_LIB"), std::env::var("KANADE_REAZON_DIR")) else {
        eprintln!("KANADE_SHERPA_LIB / KANADE_REAZON_DIR が無いので飛ばす");
        return;
    };
    let t = tmp("sherpa");
    let files: Vec<String> = kanade_voice::catalog::REAZON_FILES.iter().map(|s| s.to_string()).collect();
    for f in &files {
        let mut b = std::fs::read(PathBuf::from(&dir).join(f)).unwrap();
        if f.starts_with("decoder") {
            b[1000..1004].copy_from_slice(&[0xff; 4]);
        }
        std::fs::write(t.0.join(f), b).unwrap();
    }
    let (g, _) = guard(&t.0);
    let job = |d: PathBuf| ModelJob::Sherpa { library: lib.clone().into(), kind: kanade_asr::ModelKind::Transducer, dir: d, files: files.clone() };
    job(t.0.clone()).check_format().expect("形は通る（中身だけ壊れている）");
    let e = g.check(&job(t.0.clone())).unwrap_err();
    assert!(e.contains("試し読みで失敗"), "{e}");
    g.check(&job(PathBuf::from(&dir))).expect("本物は通る");
}

/// 選んだ確定のモデルが壊れていれば、既定のモデルも試し、どちらもだめなら None（音声なしで動き続ける）。
/// ここでは両方とも形が壊れている（子は起こさない）
#[test]
fn broken_chosen_model_falls_back_then_none() {
    use kanade_server::voice::{ModelPlaces, Models};
    use kanade_voice::catalog::{VoiceFinal, WHISPER_KOTOBA};
    let t = tmp("fallback");
    let fallback = VoiceFinal::default_model();
    for m in [WHISPER_KOTOBA, fallback] {
        if m.files.is_empty() {
            std::fs::write(t.0.join(m.path), b"broken").unwrap();
        } else {
            std::fs::create_dir_all(t.0.join(m.path)).unwrap();
            for f in m.files {
                std::fs::write(t.0.join(m.path).join(f), b"broken").unwrap();
            }
        }
    }
    let (g, _) = guard(&t.0);
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let l = log.clone();
    let places = ModelPlaces {
        data: t.0.clone(),
        whisper_library: t.0.join("no-whisper.so"),
        sherpa_library: t.0.join("no-sherpa.so"),
        guard: Some(Arc::new(g)),
    };
    let mut models = Models::new(places, Arc::new(move |s: &str| l.lock().unwrap().push(s.to_string())));
    assert!(models.get(false, WHISPER_KOTOBA).is_none());
    // 開けなかったものは、ファイルが入れ替わるまで試し直さない（認識のたびに読み直さない）
    assert!(models.get(false, WHISPER_KOTOBA).is_none());
    let log = log.lock().unwrap();
    assert_eq!(log.iter().filter(|l| l.contains("を読めない")).count(), 2, "{log:?}");
    for id in [WHISPER_KOTOBA.id, fallback.id] {
        assert!(log.iter().any(|l| l.starts_with(&format!("{id} を読めない: 形が壊れている"))), "{id}: {log:?}");
    }
}
