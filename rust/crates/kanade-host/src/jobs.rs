//! 並べ替えの依頼の受け箱（設計 4 章 R1・R2）。種類ごとに 1 つ（最新だけ残す）と世代の数。
//! 手順 1 では「積むだけ」: 作業のスレッド・中断は手順 2 で足す。受け箱は `enable` するまで何も積まない
//! （Kotlin の `reranker == null` と同じ。依頼は捨てる）

use kanade_engine::ImeCommand;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

#[derive(Default)]
struct Inbox {
    /// 文・文節の並べ替え（`RequestRerank`）
    rerank: Option<(u64, ImeCommand)>,
    /// 予測の並べ替え（`RequestPredictionRank`）
    predict: Option<(u64, ImeCommand)>,
}

#[derive(Default)]
pub struct Jobs {
    enabled: AtomicBool,
    inbox: Mutex<Inbox>,
    rerank_gen: AtomicU64,
    predict_gen: AtomicU64,
}

impl Jobs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enable(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// 並べ替えの依頼を積む（前のものは捨てて上書き）。積んでから世代を 1 つ進める（R2）
    pub fn push_rerank(&self, cmd: ImeCommand) {
        if !self.enabled() {
            return;
        }
        let mut b = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let g = self.rerank_gen.fetch_add(1, Ordering::SeqCst) + 1;
        b.rerank = Some((g, cmd));
    }

    /// 予測の並べ替えの依頼を積む（`push_rerank` と同じ。予測の世代だけ進める）
    pub fn push_prediction(&self, cmd: ImeCommand) {
        if !self.enabled() {
            return;
        }
        let mut b = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let g = self.predict_gen.fetch_add(1, Ordering::SeqCst) + 1;
        b.predict = Some((g, cmd));
    }

    /// 取り出す（並べ替えを予測より先に。R3）。世代つき
    pub fn take(&self) -> Option<(u64, ImeCommand)> {
        let mut b = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        b.rerank.take().or_else(|| b.predict.take())
    }

    pub fn rerank_gen(&self) -> u64 {
        self.rerank_gen.load(Ordering::SeqCst)
    }

    pub fn predict_gen(&self) -> u64 {
        self.predict_gen.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    fn rerank(id: i64) -> ImeCommand {
        ImeCommand::RequestRerank {
            id,
            left_context: vec![],
            reading: u16s("あ"),
            candidates: vec![],
            right_context: vec![],
            sentence: false,
        }
    }

    fn pred(id: i64) -> ImeCommand {
        ImeCommand::RequestPredictionRank { id, left_context: vec![], items: vec![] }
    }

    #[test]
    fn disabled_inbox_drops_everything() {
        let j = Jobs::new();
        j.push_rerank(rerank(1));
        assert!(j.take().is_none());
        assert_eq!(j.rerank_gen(), 0);
    }

    #[test]
    fn newest_wins_per_kind_and_rerank_goes_first() {
        let j = Jobs::new();
        j.enable();
        j.push_prediction(pred(1));
        j.push_rerank(rerank(2));
        j.push_rerank(rerank(3));
        j.push_prediction(pred(4));
        assert_eq!((j.rerank_gen(), j.predict_gen()), (2, 2));
        let (g, c) = j.take().unwrap();
        assert_eq!((g, c), (2, rerank(3)));
        let (g, c) = j.take().unwrap();
        assert_eq!((g, c), (2, pred(4)));
        assert!(j.take().is_none());
    }
}
