//! 壊れたモデルでエンジンを落とさない（docs/decisions.md 2026-12-01「壊れたモデル・辞書」）。
//!
//! ネイティブ（llama.cpp・whisper.cpp・sherpa-onnx）は、壊れたファイルで abort・C++ の例外の突き抜け・巨大な確保を起こし、
//! 同じプロセスの中では拾えない。そこで自分の中で開く前に
//! 1. 形を確かめる（kanade-modelcheck。速い）
//! 2. 子プロセス（`kanade-engine probe …`）で開いて小さな推論を 1 回し、終わり方を見る（メモリに上限・時間切れつき）
//!
//! の順に通ったものだけを開く。結果はキャッシュのフォルダの `model-check.tsv` に、ファイルの大きさ・更新時刻を鍵にして覚える
//! （2 回目からは子を起こさない。ファイルを替えれば確かめ直す）。

use kanade_asr::ModelKind;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 確かめるもの
#[derive(Clone, Debug)]
pub enum ModelJob {
    Zenz { library: PathBuf, model: PathBuf },
    Whisper { library: PathBuf, model: PathBuf },
    /// `files` は `dir` の中の、そろっているべきファイル（.onnx と tokens.txt）
    Sherpa { library: PathBuf, kind: ModelKind, dir: PathBuf, files: Vec<String> },
    /// 試験用: 子が `abort`・`hang`・`alloc`（64GiB を確保）・`ok` をする。覚えない
    #[doc(hidden)]
    SelfTest(&'static str),
}

fn kind_name(k: ModelKind) -> &'static str {
    match k {
        ModelKind::Transducer => "transducer",
        ModelKind::NemoTransducer => "nemo-transducer",
        ModelKind::NemoCtc => "nemo-ctc",
        ModelKind::SenseVoice => "sense-voice",
    }
}

fn kind_of(s: &str) -> Option<ModelKind> {
    Some(match s {
        "transducer" => ModelKind::Transducer,
        "nemo-transducer" => ModelKind::NemoTransducer,
        "nemo-ctc" => ModelKind::NemoCtc,
        "sense-voice" => ModelKind::SenseVoice,
        _ => return None,
    })
}

impl ModelJob {
    /// 子に渡す引数（`probe` の後ろ）
    pub fn args(&self) -> Vec<String> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        match self {
            ModelJob::Zenz { library, model } => vec!["zenz".into(), s(library), s(model)],
            ModelJob::Whisper { library, model } => vec!["whisper".into(), s(library), s(model)],
            ModelJob::Sherpa { library, kind, dir, .. } => vec!["sherpa".into(), s(library), kind_name(*kind).into(), s(dir)],
            ModelJob::SelfTest(what) => vec![format!("selftest-{what}")],
        }
    }

    /// 中身の決まるファイル（ライブラリを含む）
    fn files(&self) -> Vec<PathBuf> {
        match self {
            ModelJob::Zenz { library, model } | ModelJob::Whisper { library, model } => vec![library.clone(), model.clone()],
            ModelJob::Sherpa { library, dir, files, .. } => {
                std::iter::once(library.clone()).chain(files.iter().map(|f| dir.join(f))).collect()
            }
            ModelJob::SelfTest(_) => Vec::new(),
        }
    }

    fn model_bytes(&self) -> u64 {
        self.files().iter().skip(1).filter_map(|p| std::fs::metadata(p).ok()).fold(0u64, |a, m| a.saturating_add(m.len()))
    }

    /// 形の検査（kanade-modelcheck）
    pub fn check_format(&self) -> Result<(), String> {
        use kanade_modelcheck::*;
        match self {
            ModelJob::Zenz { model, .. } => check_gguf(model),
            ModelJob::Whisper { model, .. } => check_whisper(model),
            ModelJob::Sherpa { dir, files, .. } => files.iter().try_for_each(|f| {
                let p = dir.join(f);
                let r = if f.ends_with(".onnx") {
                    check_onnx(&p)
                } else if f.ends_with(".txt") {
                    check_tokens(&p)
                } else {
                    Ok(())
                };
                r.map_err(|e| format!("{f}: {e}"))
            }),
            ModelJob::SelfTest(_) => Ok(()),
        }
    }

    /// 覚えておく鍵（種類・各ファイルのパス・大きさ・更新時刻）。どれかのファイルが無ければ `None`
    fn key(&self) -> Option<String> {
        if let ModelJob::SelfTest(_) = self {
            return None;
        }
        let mut k = self.args()[0].clone();
        if let ModelJob::Sherpa { kind, .. } = self {
            k.push(' ');
            k.push_str(kind_name(*kind));
        }
        for p in self.files() {
            let m = std::fs::metadata(&p).ok()?;
            let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            k.push_str(&format!(" {}:{}:{}", p.display(), m.len(), t));
        }
        Some(k.replace(['\t', '\n'], " "))
    }
}

/// 試し読みの係（zenz の作業のスレッドと音声の作業のスレッドで共有する）
pub struct ModelGuard {
    /// 子として起こす実行ファイル（`None` なら試し読みをせず、形の検査だけ。試験・CLI）
    exe: Option<PathBuf>,
    record: PathBuf,
    log: Log,
    timeout: Duration,
    /// この起動の間だけ使わないもの（時間切れ。録音のたびに最長 180 秒の試し読みを繰り返さない）
    lock: Mutex<BTreeMap<String, String>>,
}

/// 覚えた結果（通ったか・理由）
type Book = BTreeMap<String, (bool, String)>;

impl ModelGuard {
    /// `exe` は子として起こす `kanade-engine`（`None` なら形の検査だけ）。結果は `cache/model-check.tsv` に覚える
    pub fn new(exe: Option<PathBuf>, cache: &Path, log: Log) -> ModelGuard {
        ModelGuard { exe, record: cache.join("model-check.tsv"), log, timeout: Duration::from_secs(180), lock: Mutex::default() }
    }

    pub fn with_timeout(mut self, t: Duration) -> ModelGuard {
        self.timeout = t;
        self
    }

    /// 開いてよいか。形の検査→（覚えていなければ）子での試し読み。通らなければ理由を返す
    pub fn check(&self, job: &ModelJob) -> Result<(), String> {
        let mut skipped = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let key = job.key();
        if let Some(why) = key.as_ref().and_then(|k| skipped.get(k)) {
            return Err(why.clone());
        }
        if let (Some(k), Some(_)) = (&key, &self.exe) {
            if let Some((ok, why)) = self.read().get(k) {
                return if *ok { Ok(()) } else { Err(format!("前に確かめて通らなかった: {why}")) };
            }
        }
        // 子を起こせない・時間切れ・待てない、は一時的な失敗かもしれないので覚えない（次の起動でやり直す）
        let mut remember = true;
        let result = job.check_format().map_err(|e| format!("形が壊れている: {e}")).and_then(|()| match &self.exe {
            Some(exe) => self.probe(exe, job).map_err(|(why, keep)| {
                remember = keep;
                why
            }),
            None => Ok(()),
        });
        if let (Some(k), Err(why), false) = (&key, &result, remember) {
            if why.contains("終わらない") {
                skipped.insert(k.clone(), why.clone());
            }
        }
        if let (Some(k), Some(_), true) = (key, &self.exe, remember) {
            let mut book = self.read();
            book.insert(k, (result.is_ok(), result.clone().err().unwrap_or_default()));
            self.write(&book);
        }
        result
    }

    fn read(&self) -> Book {
        let text = std::fs::read_to_string(&self.record).unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let mut it = l.splitn(3, '\t');
                let (k, ok, why) = (it.next()?, it.next()?, it.next().unwrap_or(""));
                Some((k.to_string(), (ok == "ok", why.to_string())))
            })
            .collect()
    }

    fn write(&self, book: &Book) {
        let mut text = String::new();
        for (k, (ok, why)) in book {
            text.push_str(&format!("{k}\t{}\t{}\n", if *ok { "ok" } else { "ng" }, why.replace(['\t', '\n'], " ")));
        }
        let tmp = self.record.with_extension(format!("tsv.part{}", std::process::id()));
        let done = self
            .record
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, &self.record));
        if let Err(e) = done {
            (self.log)(&format!("試し読みの結果を書けない: {e}"));
        }
    }

    /// Err は（理由, 覚えてよいか）
    fn probe(&self, exe: &Path, job: &ModelJob) -> Result<(), (String, bool)> {
        let started = Instant::now();
        // 子のメモリの上限。Linux は rlimit、Windows は Job object、macOS は親が見張る
        let limit = (2u64 << 30).saturating_add(job.model_bytes().saturating_mul(4));
        let mut cmd = Command::new(exe);
        cmd.arg("probe").args(job.args()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // macOS は RLIMIT_AS を下げられない（setrlimit が EINVAL。付けると子が起こせない）
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            use std::os::unix::process::CommandExt;
            // 壊れた寸法で巨大な確保をしても PC 全体を巻き込まないよう、子の仮想メモリに上限を付ける
            // SAFETY: fork の後・exec の前に setrlimit を呼ぶだけ（async-signal-safe）
            unsafe {
                cmd.pre_exec(move || {
                    // 親が先に終わったら子も終える
                    #[cfg(target_os = "linux")]
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                    let r = libc::rlimit { rlim_cur: limit as libc::rlim_t, rlim_max: limit as libc::rlim_t };
                    if libc::setrlimit(libc::RLIMIT_AS, &r) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // 窓の無いエンジンから起こすので、子のコンソールの窓を出さない（CREATE_NO_WINDOW）
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| (format!("試し読みの子を起こせない: {e}"), false))?;
        // Windows: 子を、メモリの上限つきの Job object に入れる（起こした直後に入れるので、入る前のわずかな間は上限が無い）
        #[cfg(windows)]
        let _job = windows_job::limit(&child, limit);
        let tail = |r: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut r) = r {
                    let mut chunk = [0u8; 8192];
                    while let Ok(n) = r.read(&mut chunk) {
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.len() > 8192 {
                            buf.drain(..buf.len() - 4096);
                        }
                    }
                }
                buf
            })
        };
        let out = tail(child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
        let err = tail(child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
        let mut over = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if started.elapsed() >= self.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) if over_limit(child.id(), limit) => {
                    over = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err((format!("試し読みの子を待てない: {e}"), false)),
            }
        };
        let out = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
        let err = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
        let last = |s: &str| s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(300).collect::<String>();
        let ms = started.elapsed().as_millis();
        let result = match status {
            None if over => Err((format!("試し読みがメモリの上限（{} MB）を超えた", limit >> 20), true)),
            None => Err((format!("試し読みが {} 秒で終わらない", self.timeout.as_secs()), false)),
            Some(s) if s.success() && out.lines().any(|l| l == "probe ok") => Ok(()),
            Some(s) => {
                let why = if out.contains("probe ng") { last(&out) } else { last(&err) };
                Err((format!("試し読みで失敗（{}）: {why}", describe(s)), !killed(s)))
            }
        };
        (self.log)(&format!("{} の試し読み {ms}ms: {}", job.args()[0], result.as_ref().map_or_else(|e| e.0.as_str(), |()| "ok")));
        result
    }
}

/// macOS: 子が実際に使っているメモリ（アクティビティモニタの「メモリ」）が上限を超えたか。ほかの OS は起こすときに上限を付けるので常に false
#[cfg(target_os = "macos")]
fn over_limit(pid: u32, limit: u64) -> bool {
    // SAFETY: 全部 0 で正しい値になる素の構造体
    let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: RUSAGE_INFO_V2 の大きさの領域を渡す。失敗すれば中身は使わない
    let r = unsafe { libc::proc_pid_rusage(pid as libc::c_int, libc::RUSAGE_INFO_V2, (&mut info as *mut libc::rusage_info_v2).cast()) };
    r == 0 && info.ri_phys_footprint > limit
}

#[cfg(not(target_os = "macos"))]
fn over_limit(_pid: u32, _limit: u64) -> bool {
    false
}

/// SIGKILL で終わった（メモリ不足の始末など、モデルのせいとは限らないので覚えない）
fn killed(s: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        s.signal() == Some(libc::SIGKILL)
    }
    #[cfg(not(unix))]
    {
        let _ = s;
        false
    }
}

fn describe(s: std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = s.signal() {
            return format!("シグナル {sig} で落ちた");
        }
    }
    match s.code() {
        Some(c) => format!("終わりの番号 {c}"),
        None => "落ちた".into(),
    }
}

/// 子の側（`kanade-engine probe <zenz|whisper|sherpa> …`）。開いて小さな推論を 1 回し、通れば `probe ok` を出す
pub fn run_probe(args: &[String]) -> Result<(), String> {
    let a = |i: usize| args.get(i).map(PathBuf::from).ok_or("引数が足りない");
    match args.first().map(String::as_str) {
        Some("zenz") => {
            use kanade_lm::LanguageModel;
            let mut m = kanade_lm::ZenzModel::open(&a(1)?, &a(2)?, 1)?;
            let r = kanade_text::u16s;
            m.score(&r("今日は"), &r("かんじ"), &[r("漢字"), r("感じ")], &[]).map_err(|e| format!("推論の失敗: {e}"))?;
            m.generate(&[], &r("かんじ"), &[]).map_err(|e| format!("推論の失敗: {e}"))?;
        }
        Some("whisper") => {
            // 開くだけ（whisper は 1 秒でも 30 秒の窓を推論するので、kotoba は 2 スレッドで約 28 秒かかる。
            // 開くときに寸法・テンソルの名前と形・長さを全部確かめるので、壊れたファイルはここで止まる）
            kanade_asr::WhisperModel::open(&a(1)?, &a(2)?, 1)?;
        }
        Some("sherpa") => {
            let kind = args.get(2).and_then(|k| kind_of(k)).ok_or("知らない種類")?;
            let sherpa = kanade_asr::Sherpa::open(a(1)?).map_err(|e| e.to_string())?;
            let rec = sherpa.recognizer(kind, &a(3)?, 1).map_err(|e| e.to_string())?;
            let pcm: Vec<f32> = (0..16000).map(|i| ((i * 7919 % 200) as f32 - 100.0) / 2000.0).collect();
            let _ = rec.recognize(&pcm);
        }
        Some("selftest-ok") => {}
        Some("selftest-abort") => std::process::abort(),
        Some("selftest-hang") => std::thread::sleep(Duration::from_secs(600)),
        Some("selftest-alloc") => {
            let mut v: Vec<u8> = Vec::new();
            v.try_reserve_exact(64 << 30).map_err(|e| format!("確保できない: {e}"))?;
            // 上限が無ければ確保できてしまう（仮想だけ）。上限があることを確かめる試験なので失敗として返す
            return Err("64GiB を確保できた（上限が効いていない）".into());
        }
        _ => return Err("probe <zenz|whisper|sherpa> …".into()),
    }
    Ok(())
}

#[cfg(windows)]
mod windows_job {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    };

    /// 閉じると中の子も終わる（KILL_ON_JOB_CLOSE）。子を待ち終えてから落とす
    pub struct Job(HANDLE);

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: CreateJobObjectW で得た取っ手を 1 回だけ閉じる
            unsafe { CloseHandle(self.0) };
        }
    }

    /// 子のプロセスのメモリ（commit）に上限を付ける。できなければ None（上限なしで続ける）
    pub fn limit(child: &std::process::Child, bytes: u64) -> Option<Job> {
        // SAFETY: Win32 の呼び出し。取っ手は Job が持ち、子の取っ手は child が生きている間だけ使う
        unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() {
                return None;
            }
            let job = Job(h);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            info.ProcessMemoryLimit = bytes as usize;
            let ok = SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 || AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
                return None;
            }
            Some(job)
        }
    }
}
