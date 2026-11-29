//! 言語モデル（zenz）のつなぎ。docs/RUST-PHASE2-DESIGN.md 3 章・8 章 2・3・8
//!
//! - [`LanguageModel`]: 並べ替えと確かめて直す処理が使う口（Kotlin の `core/convert/LanguageModel`）。同期で `&mut self`
//! - [`NativeLm`]: ネイティブ（`libkanade_zenz` の C の口 `kz_*`）との境。プロンプトを組んだ後のバイト列でやりとりする。
//!   本物は [`zenz::NativeZenz`]（libloading で開く）、試験は [`replay::ReplayModel`]（Kotlin の記録を順に読む）
//! - [`zenz::Zenz`]: [`NativeLm`] にプロンプトの組み立て（[`prompt`]）を被せて [`LanguageModel`] にしたもの（Kotlin の `ZenzModel`）
//! - [`reranker::Reranker`]: 並べ替え・確かめて直す・予測の並べ替え（Kotlin の `Reranker`）
//! - 中断の旗は [`LanguageModel::clear_cancel`] で仕事の頭に1回だけ下ろす。`score` などは下ろさない。
//!   中断は [`LmError::Interrupted`] で返り、`?` で仕事全体を抜ける

pub mod prompt;
pub mod replay;
pub mod reranker;
pub mod zenz;

use kanade_text::U16String;
use std::sync::{Arc, Mutex};

pub use replay::ReplayModel;
pub use reranker::{RerankRequest, RerankResult, Reranker};
pub use zenz::{NativeZenz, Zenz, ZenzModel};

/// 言語モデルの失敗。host はどちらも「答えなし」として扱い、評価の道具は `Failed` で止める
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LmError {
    /// 中断の旗が上がった（新しい依頼が来た・閉じる）
    Interrupted,
    /// ネイティブの失敗（C の口の負の戻り値。再生の食い違いは [`replay::MISMATCH`]）
    Failed(i32),
}

impl std::fmt::Display for LmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LmError::Interrupted => write!(f, "中断"),
            LmError::Failed(c) => write!(f, "失敗（{c}）"),
        }
    }
}

impl std::error::Error for LmError {}

/// 並べ替え・確かめて直す処理が使う言語モデルの口（Kotlin の `LanguageModel`）。文字列は UTF-16 の単位
pub trait LanguageModel {
    /// `left` に続けて `reading`（ひらがな）を各候補に変換するときの対数確率
    fn score(
        &mut self,
        left: &[u16],
        reading: &[u16],
        candidates: &[U16String],
        right: &[u16],
    ) -> Result<Vec<f32>, LmError>;

    /// `reading` をモデルだけで変換した結果（貪欲生成）。空・途中で切れたら `None`
    fn generate(
        &mut self,
        left: &[u16],
        reading: &[u16],
        right: &[u16],
    ) -> Result<Option<U16String>, LmError>;

    /// `left` に続けて、読みとその変換の組が出てくる対数確率。対応しなければ `None`
    fn score_readings(
        &mut self,
        _left: &[u16],
        _items: &[(U16String, U16String)],
    ) -> Result<Option<Vec<f32>>, LmError> {
        Ok(None)
    }

    /// Zenzai の検証。合格なら空、ずれたらそこまでの表記＋モデルが選んだ文字。対応しなければ空（直さない）
    fn verify(
        &mut self,
        _left: &[u16],
        _reading: &[u16],
        _candidate: &[u16],
        _right: &[u16],
    ) -> Result<U16String, LmError> {
        Ok(Vec::new())
    }

    /// 別のスレッドから中断するための取っ手
    fn canceller(&self) -> CancelHandle {
        CancelHandle::none()
    }

    /// 中断の旗を下ろす。仕事（1回の並べ替え・直す）の頭で1回だけ呼ぶ
    fn clear_cancel(&mut self) {}

    /// 変換のプロフィールを替える（空なら付けない）。対応しないモデルは何もしない
    fn set_profile(&mut self, _profile: &[u16]) {}
}

/// ネイティブとの境（C の口 `kz_score`・`kz_verify`・`kz_greedy`）。入力はプロンプトを組んで UTF-8 にした後のバイト列
pub trait NativeLm {
    fn score(&mut self, prompt: &[u8], candidates: &[Vec<u8>]) -> Result<Vec<f32>, LmError>;
    fn verify(&mut self, prompt: &[u8], candidate: &[u8]) -> Result<Vec<u8>, LmError>;
    fn greedy(&mut self, prompt: &[u8], max_tokens: i32) -> Result<Vec<u8>, LmError>;
    fn canceller(&self) -> CancelHandle {
        CancelHandle::none()
    }
    fn clear_cancel(&mut self) {}
}

/// 中断の旗を上げる関数と、その相手（ネイティブのハンドル）
pub(crate) struct CancelTarget {
    pub(crate) handle: *mut std::ffi::c_void,
    pub(crate) cancel: unsafe extern "C" fn(*mut std::ffi::c_void),
}

// SAFETY: ハンドルは kz_cancel にだけ渡す。kz_cancel はどのスレッドからでも呼べる（zenz_capi.h）
unsafe impl Send for CancelTarget {}

/// 別のスレッドから推論を止める取っ手（Send + Sync）。生死の旗つきの小さな錠を持つ:
/// `cancel` は錠を取って生きていれば旗を上げ、モデルの `Drop` は錠を取って死んだ印を書いてから free する。
/// 推論の錠（`&mut self`）は待たない
#[derive(Clone)]
pub struct CancelHandle(Cancel);

#[derive(Clone)]
enum Cancel {
    None,
    Native(Arc<Mutex<Option<CancelTarget>>>),
    Func(Arc<dyn Fn() + Send + Sync>),
}

impl CancelHandle {
    /// 何もしない取っ手（再生のモデルなど）
    pub fn none() -> CancelHandle {
        CancelHandle(Cancel::None)
    }

    pub(crate) fn new(target: CancelTarget) -> (CancelHandle, Arc<Mutex<Option<CancelTarget>>>) {
        let cell = Arc::new(Mutex::new(Some(target)));
        (CancelHandle(Cancel::Native(cell.clone())), cell)
    }

    /// 関数を呼ぶ取っ手（試験の偽のモデル。関数はどのスレッドからでも呼べること）
    pub fn from_fn(f: impl Fn() + Send + Sync + 'static) -> CancelHandle {
        CancelHandle(Cancel::Func(Arc::new(f)))
    }

    /// 実行中の推論を止める。モデルが閉じた後なら何もしない
    pub fn cancel(&self) {
        match &self.0 {
            Cancel::None => {}
            Cancel::Func(f) => f(),
            Cancel::Native(cell) => {
                let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(t) = guard.as_ref() {
                    // SAFETY: 錠を持っている間はハンドルが生きている（Drop は錠を取って None にしてから free する）
                    unsafe { (t.cancel)(t.handle) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count(_: *mut std::ffi::c_void) {
        CALLS.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn cancel_after_death_does_nothing() {
        let (h, cell) = CancelHandle::new(CancelTarget {
            handle: std::ptr::null_mut(),
            cancel: count,
        });
        let h2 = h.clone();
        std::thread::spawn(move || h2.cancel()).join().unwrap();
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        // モデルの Drop と同じ: 死んだ印を書く
        cell.lock().unwrap().take();
        h.cancel();
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        CancelHandle::none().cancel();
    }
}
