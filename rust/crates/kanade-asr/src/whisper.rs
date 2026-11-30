//! whisper.cpp（Kotlin の `WhisperModel`）。ネイティブは `libkanade_whisper` の C の口（native/whisper/whisper_capi.h）を libloading で開く。
//!
//! - ライブラリは一度開いたら閉じない（`static` に置く。zenz と同じ。ggml の全体の状態を dlclose で壊さないため）
//! - 出力のバイト列はライブラリが確保し、`kw_bytes_free` で返す。長さ 0（ptr が NULL）には `from_raw_parts` を使わない
//! - 1 つのモデルを同時に 2 つのスレッドから使わない（`&mut self`）。中断だけは [`WhisperCancel`] からどのスレッドでも

use kanade_voice::catalog::{is_silent, should_drop};
use kanade_voice::jchar;
use libloading::Library;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// この版の C の口を期待する（`KW_ABI_VERSION`）
pub const ABI_VERSION: u32 = 1;
/// 句読点を付けた日本語の書き方を促す手本（whisper はプロンプトの文体に寄る。Kotlin の `DEFAULT_PROMPT`）
pub const DEFAULT_PROMPT: &str = "以下は、日本語の話し言葉を、句読点を付けて書き起こしたものです。";

#[repr(C)]
struct KwBytes {
    ptr: *mut u8,
    len: usize,
}

type Handle = *mut c_void;

struct Api {
    init: unsafe extern "C" fn(*const u8, usize, i32) -> Handle,
    free: unsafe extern "C" fn(Handle),
    cancel: unsafe extern "C" fn(Handle),
    transcribe: unsafe extern "C" fn(Handle, *const f32, usize, *const u8, usize, *const u8, usize, *mut KwBytes) -> i32,
    bytes_free: unsafe extern "C" fn(KwBytes),
}

struct Loaded {
    path: PathBuf,
    _lib: Library,
    api: Api,
}

static LOADED: Mutex<Option<&'static Loaded>> = Mutex::new(None);

/// ライブラリを開く（2 回目からは開いたものを返す。別のパスなら誤り）
fn load(path: &Path) -> Result<&'static Api, String> {
    let mut slot = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = *slot {
        if l.path != path {
            return Err(format!("whisper のライブラリは {} を開いている（{} は開けない）", l.path.display(), path.display()));
        }
        return Ok(&l.api);
    }
    // SAFETY: libkanade_whisper の初期化は ggml の全体の状態を作るだけ。下で版を確かめてから使う
    let lib = unsafe { Library::new(path) }.map_err(|e| format!("{} を開けない: {e}", path.display()))?;
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: 型は native/whisper/whisper_capi.h の宣言と合わせている（版は kw_abi_version で確かめる）
            *unsafe { lib.get($name) }.map_err(|e| format!("{} が無い: {e}", String::from_utf8_lossy($name)))?
        };
    }
    let version: unsafe extern "C" fn() -> u32 = sym!(b"kw_abi_version");
    // SAFETY: 引数のない関数
    let v = unsafe { version() };
    if v != ABI_VERSION {
        return Err(format!("whisper の C の口の版が違う: {v}（期待は {ABI_VERSION}）"));
    }
    let api = Api {
        init: sym!(b"kw_init"),
        free: sym!(b"kw_free"),
        cancel: sym!(b"kw_cancel"),
        transcribe: sym!(b"kw_transcribe"),
        bytes_free: sym!(b"kw_bytes_free"),
    };
    let loaded: &'static Loaded = Box::leak(Box::new(Loaded { path: path.to_path_buf(), _lib: lib, api }));
    *slot = Some(loaded);
    Ok(&loaded.api)
}

/// 中断の口（どのスレッドからでも呼べる。モデルを放した後は何もしない）
#[derive(Clone)]
pub struct WhisperCancel {
    api: &'static Api,
    alive: Arc<Mutex<Option<usize>>>,
}

impl WhisperCancel {
    pub fn cancel(&self) {
        let g = self.alive.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = *g {
            // SAFETY: 錠の中で、まだ放していないハンドルにだけ呼ぶ（kw_cancel はどのスレッドからでもよい）
            unsafe { (self.api.cancel)(h as Handle) };
        }
    }
}

/// 読み込んだ whisper のモデル 1 つ
pub struct WhisperModel {
    api: &'static Api,
    handle: Handle,
    alive: Arc<Mutex<Option<usize>>>,
}

// SAFETY: ハンドルは &mut self からしか使わない（同時に呼ばない）。中断だけは WhisperCancel から
unsafe impl Send for WhisperModel {}

impl WhisperModel {
    /// `library`（libkanade_whisper）を開き、`model` の ggml を読む
    pub fn open(library: &Path, model: &Path, threads: i32) -> Result<WhisperModel, String> {
        let api = load(library)?;
        let p = model.to_string_lossy();
        // SAFETY: パスのバイト列と長さを渡す（ライブラリは写しを取る）
        let handle = unsafe { (api.init)(p.as_ptr(), p.len(), threads) };
        if handle.is_null() {
            return Err(format!("{} を読めない", model.display()));
        }
        Ok(WhisperModel { api, handle, alive: Arc::new(Mutex::new(Some(handle as usize))) })
    }

    pub fn canceller(&self) -> WhisperCancel {
        WhisperCancel { api: self.api, alive: self.alive.clone() }
    }

    /// 生の文字（UTF-8。中断・失敗は `None`）。`language` が空なら ja、`prompt` が空なら手本なし
    pub fn transcribe_raw(&mut self, pcm: &[f32], language: &str, prompt: &str) -> Option<String> {
        let mut out = KwBytes { ptr: std::ptr::null_mut(), len: 0 };
        // SAFETY: すべて呼んでいる間だけ有効な借用。out はライブラリが書く
        let rc = unsafe {
            (self.api.transcribe)(
                self.handle,
                pcm.as_ptr(),
                pcm.len(),
                language.as_ptr(),
                language.len(),
                prompt.as_ptr(),
                prompt.len(),
                &mut out,
            )
        };
        if rc != 0 {
            return None;
        }
        if out.ptr.is_null() || out.len == 0 {
            return Some(String::new());
        }
        // SAFETY: ライブラリが確保した len バイト。読んだら返す
        let s = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(out.ptr, out.len) }).into_owned();
        // SAFETY: kw_transcribe が確保したものを 1 回だけ返す
        unsafe { (self.api.bytes_free)(out) };
        Some(s)
    }

    /// 16kHz・モノラル・-1〜1 の音声を文字にする。ほぼ無音・中断・失敗・幻聴（よく出る決まり文句）は `None`（Kotlin の `WhisperModel.transcribe`）
    pub fn transcribe(&mut self, pcm: &[f32], language: &str, prompt: &str) -> Option<String> {
        if is_silent(pcm) {
            return None;
        }
        let raw = self.transcribe_raw(pcm, language, prompt)?;
        let u: Vec<u16> = raw.encode_utf16().collect();
        let text = String::from_utf16_lossy(jchar::trim(&u));
        (!text.is_empty() && !should_drop(&text)).then_some(text)
    }
}

impl Drop for WhisperModel {
    fn drop(&mut self) {
        // 中断の口が放した後のハンドルを触らないよう、錠の中で印を消してから放す
        let mut g = self.alive.lock().unwrap_or_else(|e| e.into_inner());
        *g = None;
        // SAFETY: kw_init が返したハンドルを 1 回だけ放す
        unsafe { (self.api.free)(self.handle) };
    }
}
