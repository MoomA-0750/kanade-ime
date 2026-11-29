//! zenz（Kotlin の `ZenzModel`）。ネイティブは `libkanade_zenz` の C の口（native/zenz_capi.h）を libloading で開く。
//!
//! - ライブラリは一度開いたら閉じない（`static` に置く。dlclose で llama.cpp のスレッドや全体の状態が壊れうるため）
//! - 出力のバイト列はライブラリが確保し、`kz_bytes_free` で返す。長さ 0（ptr が NULL）には `from_raw_parts` を使わない

use crate::prompt::{prompt, reading_item, readings_prompt};
use kanade_text::{utf16_to_utf8_java, utf8_to_utf16_lossy};
use crate::{CancelHandle, CancelTarget, LanguageModel, LmError, NativeLm};
use kanade_text::U16String;
use libloading::Library;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// この版の C の口を期待する（native/zenz_capi.h の `KZ_ABI_VERSION`）
pub const ABI_VERSION: u32 = 1;

#[repr(C)]
struct KzBytes {
    ptr: *mut u8,
    len: usize,
}

type Handle = *mut c_void;

/// C の口の関数（ライブラリは閉じないので、取り出した関数の指す先はずっと有効）
struct Api {
    init: unsafe extern "C" fn(*const u8, usize, i32, i32) -> Handle,
    free: unsafe extern "C" fn(Handle),
    cancel: unsafe extern "C" fn(Handle),
    clear_cancel: unsafe extern "C" fn(Handle),
    set_threads: unsafe extern "C" fn(Handle, i32),
    score: unsafe extern "C" fn(
        Handle,
        *const u8,
        usize,
        *const *const u8,
        *const usize,
        usize,
        *mut f32,
    ) -> i32,
    verify: unsafe extern "C" fn(Handle, *const u8, usize, *const u8, usize, *mut KzBytes) -> i32,
    greedy: unsafe extern "C" fn(Handle, *const u8, usize, i32, *mut KzBytes) -> i32,
    bytes_free: unsafe extern "C" fn(KzBytes),
}

struct Loaded {
    path: PathBuf,
    _lib: Library,
    api: Api,
}

static LOADED: Mutex<Option<&'static Loaded>> = Mutex::new(None);

/// ライブラリを開く（2回目からは開いたものを返す。別のパスなら誤り）
fn load(path: &Path) -> Result<&'static Api, String> {
    let mut slot = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = *slot {
        if l.path != path {
            return Err(format!(
                "zenz のライブラリは {} を開いている（{} は開けない）",
                l.path.display(),
                path.display()
            ));
        }
        return Ok(&l.api);
    }
    // SAFETY: libkanade_zenz の初期化は llama.cpp の全体の状態を作るだけ。下で版を確かめてから使う
    let lib =
        unsafe { Library::new(path) }.map_err(|e| format!("{} を開けない: {e}", path.display()))?;
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: 型は native/zenz_capi.h の宣言と合わせている（版は kz_abi_version で確かめる）
            *unsafe { lib.get($name) }.map_err(|e| format!("{} が無い: {e}", String::from_utf8_lossy($name)))?
        };
    }
    let version: unsafe extern "C" fn() -> u32 = sym!(b"kz_abi_version");
    // SAFETY: 引数のない関数
    let v = unsafe { version() };
    if v != ABI_VERSION {
        return Err(format!(
            "zenz の C の口の版が違う: {v}（期待は {ABI_VERSION}）"
        ));
    }
    let api = Api {
        init: sym!(b"kz_init"),
        free: sym!(b"kz_free"),
        cancel: sym!(b"kz_cancel"),
        clear_cancel: sym!(b"kz_clear_cancel"),
        set_threads: sym!(b"kz_set_threads"),
        score: sym!(b"kz_score"),
        verify: sym!(b"kz_verify"),
        greedy: sym!(b"kz_greedy"),
        bytes_free: sym!(b"kz_bytes_free"),
    };
    let loaded: &'static Loaded = Box::leak(Box::new(Loaded {
        path: path.to_path_buf(),
        _lib: lib,
        api,
    }));
    *slot = Some(loaded);
    Ok(&loaded.api)
}

fn status(rc: i32) -> Result<(), LmError> {
    match rc {
        0 => Ok(()),
        1 => Err(LmError::Interrupted),
        c => Err(LmError::Failed(c)),
    }
}

/// ネイティブの zenz の1つのハンドル（[`NativeLm`]）
pub struct NativeZenz {
    api: &'static Api,
    handle: Handle,
    alive: Arc<Mutex<Option<CancelTarget>>>,
    cancel: CancelHandle,
    /// ネイティブの呼び出し（kz_score・kz_verify・kz_greedy）に使った時間の合計（ナノ秒）。速さの物差し「全体 − ネイティブ」用
    pub native_ns: u64,
}

// SAFETY: ハンドルは &mut self からしか使わない（同時に呼ばない）。中断だけは CancelHandle から（どのスレッドからでもよい）
unsafe impl Send for NativeZenz {}

impl NativeZenz {
    /// `library`（libkanade_zenz）を開き、`model` の GGUF を読む
    pub fn open(
        library: &Path,
        model: &Path,
        threads: i32,
        n_ctx: i32,
    ) -> Result<NativeZenz, String> {
        let api = load(library)?;
        let path = model.to_string_lossy();
        // SAFETY: パスのバイト列はこの呼び出しの間だけ生きていればよい
        let handle = unsafe { (api.init)(path.as_ptr(), path.len(), threads, n_ctx) };
        if handle.is_null() {
            return Err(format!("zenz を読めない: {}", model.display()));
        }
        let (cancel, alive) = CancelHandle::new(CancelTarget {
            handle,
            cancel: api.cancel,
        });
        Ok(NativeZenz {
            native_ns: 0,
            api,
            handle,
            alive,
            cancel,
        })
    }

    /// 推論に使うスレッドの数
    pub fn set_threads(&mut self, threads: i32) {
        // SAFETY: ハンドルは生きている
        unsafe { (self.api.set_threads)(self.handle, threads) }
    }

    fn take_bytes(&self, b: KzBytes) -> Vec<u8> {
        if b.ptr.is_null() || b.len == 0 {
            if !b.ptr.is_null() {
                // SAFETY: ライブラリが確保したもの
                unsafe { (self.api.bytes_free)(b) }
            }
            return Vec::new();
        }
        // SAFETY: ptr は len バイトの確保済みの領域（kz_bytes の決まり）
        let v = unsafe { std::slice::from_raw_parts(b.ptr, b.len) }.to_vec();
        // SAFETY: ライブラリが確保したものを1回だけ返す
        unsafe { (self.api.bytes_free)(b) };
        v
    }
}

impl Drop for NativeZenz {
    fn drop(&mut self) {
        // 死んだ印を書いてから free する（cancel が free の後のハンドルに触らない）
        self.alive.lock().unwrap_or_else(|e| e.into_inner()).take();
        // SAFETY: もう誰もハンドルを使わない
        unsafe { (self.api.free)(self.handle) }
    }
}

impl NativeLm for NativeZenz {
    fn score(&mut self, prompt: &[u8], candidates: &[Vec<u8>]) -> Result<Vec<f32>, LmError> {
        let ptrs: Vec<*const u8> = candidates.iter().map(|c| c.as_ptr()).collect();
        let lens: Vec<usize> = candidates.iter().map(|c| c.len()).collect();
        let mut out = vec![0f32; candidates.len()];
        let t0 = std::time::Instant::now();
        // SAFETY: 各候補の (ptr, len) と out は呼び出しの間生きている。空の候補は len 0 で渡す（中身を読まれない）
        let rc = unsafe {
            (self.api.score)(
                self.handle,
                prompt.as_ptr(),
                prompt.len(),
                ptrs.as_ptr(),
                lens.as_ptr(),
                candidates.len(),
                out.as_mut_ptr(),
            )
        };
        self.native_ns += t0.elapsed().as_nanos() as u64;
        status(rc)?;
        Ok(out)
    }

    fn verify(&mut self, prompt: &[u8], candidate: &[u8]) -> Result<Vec<u8>, LmError> {
        let mut b = KzBytes {
            ptr: std::ptr::null_mut(),
            len: 0,
        };
        let t0 = std::time::Instant::now();
        // SAFETY: 入力は呼び出しの間生きている。出力は take_bytes で返す
        let rc = unsafe {
            (self.api.verify)(
                self.handle,
                prompt.as_ptr(),
                prompt.len(),
                candidate.as_ptr(),
                candidate.len(),
                &mut b,
            )
        };
        self.native_ns += t0.elapsed().as_nanos() as u64;
        let v = self.take_bytes(b);
        status(rc)?;
        Ok(v)
    }

    fn greedy(&mut self, prompt: &[u8], max_tokens: i32) -> Result<Vec<u8>, LmError> {
        let mut b = KzBytes {
            ptr: std::ptr::null_mut(),
            len: 0,
        };
        let t0 = std::time::Instant::now();
        // SAFETY: 同上
        let rc = unsafe {
            (self.api.greedy)(
                self.handle,
                prompt.as_ptr(),
                prompt.len(),
                max_tokens,
                &mut b,
            )
        };
        self.native_ns += t0.elapsed().as_nanos() as u64;
        let v = self.take_bytes(b);
        status(rc)?;
        Ok(v)
    }

    fn canceller(&self) -> CancelHandle {
        self.cancel.clone()
    }

    fn clear_cancel(&mut self) {
        // SAFETY: ハンドルは生きている
        unsafe { (self.api.clear_cancel)(self.handle) }
    }
}

/// プロンプトを組んでネイティブに渡す zenz v3 系（Kotlin の `ZenzModel`）。`profile` を変えたら host がエンジンの覚えを捨てる
pub struct Zenz<N: NativeLm> {
    pub native: N,
    /// 変換のプロフィール（空なら付けない）。プロンプトの先頭に置く
    pub profile: U16String,
}

/// 本物の zenz
pub type ZenzModel = Zenz<NativeZenz>;

impl ZenzModel {
    /// Kotlin の `ZenzModel.open` と同じ既定（n_ctx 512）
    pub fn open(library: &Path, model: &Path, threads: i32) -> Result<ZenzModel, String> {
        Ok(Zenz::new(NativeZenz::open(library, model, threads, 512)?))
    }
}

impl<N: NativeLm> Zenz<N> {
    pub fn new(native: N) -> Zenz<N> {
        Zenz {
            native,
            profile: Vec::new(),
        }
    }
}

impl<N: NativeLm> LanguageModel for Zenz<N> {
    fn score(
        &mut self,
        left: &[u16],
        reading: &[u16],
        candidates: &[U16String],
        right: &[u16],
    ) -> Result<Vec<f32>, LmError> {
        let p = utf16_to_utf8_java(&prompt(left, reading, right, &self.profile));
        let cands: Vec<Vec<u8>> = candidates
            .iter()
            .map(|c| utf16_to_utf8_java(&crate::prompt::normalize(c)))
            .collect();
        self.native.score(&p, &cands)
    }

    fn generate(
        &mut self,
        left: &[u16],
        reading: &[u16],
        right: &[u16],
    ) -> Result<Option<U16String>, LmError> {
        let p = utf16_to_utf8_java(&prompt(left, reading, right, &self.profile));
        // 出力はおおむね読みより短い。ずれても打ち切れるよう読みの長さ（UTF-16 の単位）＋余裕を上限にする
        let bytes = self.native.greedy(&p, reading.len() as i32 + 8)?;
        let text = utf8_to_utf16_lossy(&bytes);
        Ok((!text.is_empty() && !text.contains(&0xFFFD)).then_some(text))
    }

    fn score_readings(
        &mut self,
        left: &[u16],
        items: &[(U16String, U16String)],
    ) -> Result<Option<Vec<f32>>, LmError> {
        let p = utf16_to_utf8_java(&readings_prompt(left, &self.profile));
        let cands: Vec<Vec<u8>> = items
            .iter()
            .map(|(r, o)| utf16_to_utf8_java(&reading_item(r, o)))
            .collect();
        self.native.score(&p, &cands).map(Some)
    }

    fn verify(
        &mut self,
        left: &[u16],
        reading: &[u16],
        candidate: &[u16],
        right: &[u16],
    ) -> Result<U16String, LmError> {
        let p = utf16_to_utf8_java(&prompt(left, reading, right, &self.profile));
        let bytes = self.native.verify(
            &p,
            &utf16_to_utf8_java(&crate::prompt::normalize(candidate)),
        )?;
        if bytes.first().copied().unwrap_or(0) == 0 {
            return Ok(Vec::new());
        }
        // トークンがバイトの途中で切れていたら（UTF-8 として読めなければ）、直す手がかりにしない
        let text = utf8_to_utf16_lossy(&bytes[1..]);
        Ok(if text.contains(&0xFFFD) {
            Vec::new()
        } else {
            text
        })
    }

    fn canceller(&self) -> CancelHandle {
        self.native.canceller()
    }

    fn clear_cancel(&mut self) {
        self.native.clear_cancel()
    }

    fn set_profile(&mut self, profile: &[u16]) {
        self.profile = profile.to_vec();
    }
}
