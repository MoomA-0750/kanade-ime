//! 予測の窓（入力中の候補）。`handle` のたびに最後に付く（Kotlin の `predictionView`）

use crate::engine::*;
use crate::types::*;
use kanade_text::U16String;

impl Engine {
    pub(crate) fn prediction_candidates(&self, selected: i32) -> ImeCommand {
        ImeCommand::ShowCandidates {
            candidates: self.c.predictions.clone(),
            selected,
            anchor_offset: 0,
            labels: Vec::new(),
            prediction: true,
        }
    }

    /// 予測の候補の窓を、いまの入力に合わせて出す・隠す。変換中・括弧を選んでいる間は変換の候補の窓に任せる
    pub(crate) fn prediction_view(&mut self) -> Vec<ImeCommand> {
        if self.is_converting() || self.c.bracket_choice.is_some() {
            self.c.predictions.clear();
            self.c.predictions_for = None;
            self.c.prediction_selected = -1;
            // 窓は変換の候補・括弧の一覧に替わった
            self.s.prediction_window_shown = false;
            return Vec::new();
        }
        let r = self.reading();
        let active = self.s.settings.prediction
            && self.is_composing()
            && !self.caret_inside()
            && r.len() >= 2;
        if !active {
            let was_shown = !self.c.predictions.is_empty() || self.s.prediction_window_shown;
            self.c.predictions.clear();
            self.c.predictions_for = None;
            self.c.prediction_selected = -1;
            self.s.prediction_window_shown = false;
            return if was_shown {
                vec![ImeCommand::HideCandidates]
            } else {
                Vec::new()
            };
        }
        if self.c.predictions_for.as_deref() == Some(&r[..]) {
            return Vec::new();
        }
        self.c.predictions_for = Some(r.clone());
        self.c.prediction_selected = -1;
        let was_shown = !self.c.predictions.is_empty();
        let now = self.composing_text();
        let count = self.s.settings.prediction_count;
        // 言語モデルで並べ替えるため、出す数より多めに引く
        let items: Vec<(U16String, U16String)> = match &self.source {
            Some(src) => src
                .predict_with_readings(&r, count.saturating_mul(PREDICTION_POOL))
                .into_iter()
                .filter(|it| it.1 != now)
                .collect(),
            None => Vec::new(),
        };
        let key = (self.s.left_context.clone(), items.clone());
        let cached = self.s.prediction_rank_cache.get(&key).cloned();
        let take = count.max(0) as usize;
        self.c.predictions = match &cached {
            Some(c) => c.iter().take(take).cloned().collect(),
            None => items.iter().take(take).map(|it| it.1.clone()).collect(),
        };
        self.s.prediction_request_id += 1;
        self.c.pending_prediction = None;
        let mut cmds = Vec::new();
        if self.c.predictions.is_empty() {
            if was_shown || self.s.prediction_window_shown {
                cmds.push(ImeCommand::HideCandidates);
            } else {
                return Vec::new();
            }
        } else {
            cmds.push(self.prediction_candidates(-1));
        }
        self.s.prediction_window_shown = !self.c.predictions.is_empty();
        if cached.is_none() && items.len() >= 2 && items.iter().all(|it| !it.0.is_empty()) {
            let id = self.s.prediction_request_id;
            self.c.pending_prediction = Some((id, key));
            cmds.push(ImeCommand::RequestPredictionRank {
                id,
                left_context: self.s.left_context.clone(),
                items,
            });
        }
        cmds
    }

    /// 予測の候補の並べ替えの結果。古い依頼の結果や、もう Tab で選び始めていたら並びを変えない
    pub fn on_predictions_ranked(
        &mut self,
        id: i64,
        ranked: Vec<U16String>,
        now_ms: i64,
    ) -> Vec<ImeCommand> {
        self.s.log.now = now_ms;
        let Some((pid, _)) = &self.c.pending_prediction else {
            return Vec::new();
        };
        if *pid != id || ranked.is_empty() {
            return Vec::new();
        }
        let (_, key) = self.c.pending_prediction.take().expect("上で確かめた");
        self.s.prediction_rank_cache.put(key, ranked.clone());
        if self.c.predictions.is_empty() || self.c.prediction_selected >= 0 || self.is_converting()
        {
            return Vec::new();
        }
        let next: Vec<U16String> = ranked
            .into_iter()
            .take(self.s.settings.prediction_count.max(0) as usize)
            .collect();
        if next == self.c.predictions {
            return Vec::new();
        }
        self.c.predictions = next;
        vec![self.prediction_candidates(-1)]
    }

    /// 予測の候補を確定する
    pub(crate) fn commit_prediction(&mut self, index: usize) -> EngineResult {
        let text = self.c.predictions[index].clone();
        let reading = self.composing_reading();
        self.log_commit(&text, "prediction", &reading, None);
        self.reset_inner();
        self.append_left(&text);
        done(vec![ImeCommand::Commit(text), ImeCommand::HideCandidates])
    }
}
