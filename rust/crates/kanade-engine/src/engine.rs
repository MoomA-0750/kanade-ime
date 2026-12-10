//! 入力エンジン（Kotlin の `InputEngine`）の状態と、入力中（ローマ字・カーソル・括弧・F6〜F10・ライブ変換・直接入力・スニペット）。
//!
//! 状態は「2 層＋排他な相」（docs/RUST-PHASE2-DESIGN.md の S-c と 8 章）:
//! - [`Session`] は入力をまたいで続くもの（モード・文脈・覚え・依頼の id・予測の窓を出したか）
//! - [`Composition`] は入力 1 回分。`reset` で消す。Kotlin の欄をそのまま持つ（空でも残り香を持ち続ける。絵文字の相の間も生きている）
//! - [`Phase`] は互いに排他な相（入力中・変換中・絵文字の名前）
//!
//! 関門A までは Kotlin が正しい答えなので、Kotlin の癖（Backspace で読みを空にしても reset しない、など）も写す。

use crate::log::{InputEvent, LogState};
use crate::types::*;
use indexmap::IndexMap;
use kanade_dict::emoji::Match;
use kanade_dict::{AccessOrderMap, EmojiShortcodes, Snippets};
use kanade_text::{brackets, u16s, width, KanaUnit, RomajiConverter, RomajiTable, U16String};
use std::sync::Arc;

/// 言語モデルに渡す左文脈の長さ（azooKey と同じ）
pub const MAX_CONTEXT: usize = 40;
/// 候補を数字で選ぶときの 1 頁の件数
pub const PAGE: i32 = 9;
/// ライブ変換を始める読みの長さ（UTF-16 の単位。Kotlin の `String.length` と同じ）。これより短い間はかなのまま出す
pub const LIVE_MIN_CHARS: usize = 2;
const RERANK_CACHE_SIZE: usize = 64;
pub(crate) const PREDICTION_POOL: i32 = 2;
const MAX_REMEMBERED: usize = 300;
const MAX_TYPED: usize = 64;
pub(crate) const EMOJI_LIMIT: usize = 45;

/// 辞書（無ければ None。「空を返す辞書」とは動きが違う）
pub type Source = Arc<dyn CandidateSource>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RerankKey {
    pub left: U16String,
    pub reading: U16String,
    pub candidates: Vec<U16String>,
    pub right: U16String,
}

pub(crate) type PredKey = (U16String, Vec<(U16String, U16String)>);

/// 変換中の文節
pub(crate) struct Seg {
    pub reading: U16String,
    pub candidates: Vec<U16String>,
    pub pinned: Vec<U16String>,
    /// 利用者が候補を動かしたか（動かして 1 位以外で確定したときだけ学習する）
    pub user_chosen: bool,
    pub selected: usize,
    pub reranked: bool,
}

impl Seg {
    pub fn new(reading: U16String, candidates: Vec<U16String>, pinned: Vec<U16String>) -> Self {
        Seg {
            reading,
            candidates,
            pinned,
            user_chosen: false,
            selected: 0,
            reranked: false,
        }
    }

    pub fn surface(&self) -> &[u16] {
        &self.candidates[self.selected]
    }
}

/// 文節の候補の並べ替えの依頼（文全体として採点し、前後を外して戻す）
pub(crate) struct SegRerank {
    pub id: i64,
    pub index: usize,
    pub prefix: U16String,
    pub suffix: U16String,
}

pub(crate) struct Conv {
    /// 空にしない（変換中なら文節がある）
    pub segs: Vec<Seg>,
    pub focus: usize,
    /// 焦点を移したり縮めたりしても古い依頼が残る（Kotlin の癖。写す）
    pub seg_rerank: Option<SegRerank>,
}

pub(crate) struct EmojiState {
    /// 打った入り口の文字（`:` か `::`）
    pub lead: U16String,
    pub query: U16String,
    pub matches: Vec<Match>,
    pub selected: usize,
}

/// 互いに排他な相。入力していない（Idle）は「Typing かつ units と綴りの途中が空」という見方にする
pub(crate) enum Phase {
    Typing,
    Converting(Conv),
    Emoji(EmojiState),
}

pub(crate) struct Session {
    pub japanese: bool,
    pub settings: EngineSettings,
    pub left_context: U16String,
    pub right_context: U16String,
    pub snippets: Snippets,
    /// 最近選んだ絵文字（新しい順）
    pub emoji_recent: Vec<U16String>,
    /// 文と文節の並べ替えで同じ数を使う
    pub request_id: i64,
    pub prediction_request_id: i64,
    pub rerank_cache: AccessOrderMap<RerankKey, Vec<U16String>>,
    pub prediction_rank_cache: AccessOrderMap<PredKey, Vec<U16String>>,
    /// reset を越えて残る（Kotlin どおり）
    pub prediction_window_shown: bool,
    /// 確定した表記→読み（再変換用。再変換はフェーズ 5 の前）
    pub committed_readings: IndexMap<U16String, U16String>,
    pub segment_readings: IndexMap<U16String, U16String>,
    pub remember_readings: bool,
    /// 直接入力で続けて打った文字（スニペットのキーを見る）
    pub direct_typed: U16String,
    pub replaying_emoji: bool,
    pub log: LogState,
}

pub(crate) struct Composition {
    pub units: Vec<KanaUnit>,
    /// 未確定文字列の中のカーソル（その前にある単位の数）
    pub caret: usize,
    pub romaji: RomajiConverter,
    pub width_base: Option<(U16String, U16String)>,
    pub last_width: Option<WidthTarget>,
    pub show_reading: bool,
    /// 空の括弧の対で Space を押して括弧を替えているとき、`brackets::PAIRS` の位置
    pub bracket_choice: Option<usize>,
    pub conversions: Vec<Conversion>,
    pub pinned: Vec<U16String>,
    pub candidates: Vec<U16String>,
    pub candidates_for: Option<U16String>,
    pub pending_rerank: Option<(i64, RerankKey)>,
    pub pending_prediction: Option<(i64, PredKey)>,
    pub predictions: Vec<U16String>,
    /// -1 なら未選択
    pub prediction_selected: i32,
    pub predictions_for: Option<U16String>,
    /// 再変換の元の文字（reset でしか消えない。Converting の外に置く）
    pub reconvert_original: Option<U16String>,
    pub zenz_top: Option<U16String>,
    pub zenz_reading: U16String,
}

impl Composition {
    fn new() -> Self {
        Composition {
            units: Vec::new(),
            caret: 0,
            romaji: RomajiConverter::new(),
            width_base: None,
            last_width: None,
            show_reading: false,
            bracket_choice: None,
            conversions: Vec::new(),
            pinned: Vec::new(),
            candidates: Vec::new(),
            candidates_for: None,
            pending_rerank: None,
            pending_prediction: None,
            predictions: Vec::new(),
            prediction_selected: -1,
            predictions_for: None,
            reconvert_original: None,
            zenz_top: None,
            zenz_reading: Vec::new(),
        }
    }
}

/// 入力エンジン
pub struct Engine {
    pub(crate) s: Session,
    pub(crate) c: Composition,
    pub(crate) phase: Phase,
    pub(crate) source: Option<Source>,
    pub(crate) emoji: Arc<EmojiShortcodes>,
}

// ---- 小道具 ----

pub(crate) fn texts(units: &[KanaUnit]) -> U16String {
    units.iter().flat_map(|u| u.text.iter().copied()).collect()
}

pub(crate) fn raws(units: &[KanaUnit]) -> U16String {
    units.iter().flat_map(|u| u.raw.iter().copied()).collect()
}

pub(crate) fn cat(parts: &[&[u16]]) -> U16String {
    parts.iter().flat_map(|p| p.iter().copied()).collect()
}

/// Kotlin の `takeLast(n)`
pub(crate) fn take_last(mut s: U16String, n: usize) -> U16String {
    if s.len() > n {
        s.drain(..s.len() - n);
    }
    s
}

/// Kotlin の `distinct()`（先に出たものを残す）
pub(crate) fn distinct<T: Clone + Eq + std::hash::Hash>(v: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

pub(crate) fn pass() -> EngineResult {
    EngineResult::new(Vec::new(), false)
}

pub(crate) fn done(commands: Vec<ImeCommand>) -> EngineResult {
    EngineResult::new(commands, true)
}

fn punctuation_of(c: u16) -> Option<&'static str> {
    match c {
        0x2D => Some("ー"),
        0x2C => Some("、"),
        0x2E => Some("。"),
        0x5B => Some("「"),
        0x5D => Some("」"),
        0x2F => Some("・"),
        0x7E => Some("〜"),
        _ => None,
    }
}

/// 単位を分けたり一部を消したりしたときに、綴り（F9・F10 の元）を作り直す
pub(crate) fn raw_of(text: &[u16]) -> U16String {
    let mut out = Vec::new();
    for &c in text {
        let half = width::to_half_width_ascii(&[c]);
        if half.len() == 1 && (0x21..=0x7E).contains(&half[0]) {
            out.extend(half);
            continue;
        }
        let hira = width::to_hiragana(&[c]);
        match RomajiTable::get().reverse().get(&hira) {
            Some(r) => out.extend_from_slice(r),
            None => out.push(c),
        }
    }
    out
}

impl Engine {
    pub fn new(
        settings: EngineSettings,
        source: Option<Source>,
        emoji: Arc<EmojiShortcodes>,
    ) -> Self {
        Engine {
            s: Session {
                japanese: false,
                settings,
                left_context: Vec::new(),
                right_context: Vec::new(),
                snippets: Snippets::default(),
                emoji_recent: Vec::new(),
                request_id: 0,
                prediction_request_id: 0,
                rerank_cache: AccessOrderMap::new(RERANK_CACHE_SIZE),
                prediction_rank_cache: AccessOrderMap::new(RERANK_CACHE_SIZE),
                prediction_window_shown: false,
                committed_readings: IndexMap::new(),
                segment_readings: IndexMap::new(),
                remember_readings: true,
                direct_typed: Vec::new(),
                replaying_emoji: false,
                log: LogState::default(),
            },
            c: Composition::new(),
            phase: Phase::Typing,
            source,
            emoji,
        }
    }

    // ---- 外から見るもの・入れるもの ----

    pub fn japanese(&self) -> bool {
        self.s.japanese
    }

    pub fn settings(&self) -> &EngineSettings {
        &self.s.settings
    }

    /// 設定を替える。並べ替えの覚えを捨てる（言語モデルの設定が変わっているかもしれないため）
    pub fn set_settings(&mut self, settings: EngineSettings) {
        self.s.settings = settings;
        self.clear_rerank_cache();
    }

    pub fn clear_rerank_cache(&mut self) {
        self.s.rerank_cache.clear();
        self.s.prediction_rank_cache.clear();
    }

    pub fn snippets(&self) -> &Snippets {
        &self.s.snippets
    }

    pub fn set_snippets(&mut self, snippets: Snippets) {
        self.s.snippets = snippets;
    }

    /// 文脈を入れる（切り詰めは host が行う。Kotlin の EngineHost と同じ）
    pub fn set_context(&mut self, left: U16String, right: U16String) {
        self.s.left_context = left;
        self.s.right_context = right;
    }

    /// 左の文脈だけを入れる（音声で入れた文を足す・消すとき。Kotlin の `leftContext = …`。切り詰めは呼ぶ側）
    pub fn set_left_context(&mut self, left: U16String) {
        self.s.left_context = left;
    }

    pub fn left_context(&self) -> &[u16] {
        &self.s.left_context
    }

    pub fn right_context(&self) -> &[u16] {
        &self.s.right_context
    }

    pub fn set_remember_readings(&mut self, on: bool) {
        self.s.remember_readings = on;
    }

    /// 学習しないよう求める入力欄にいるあいだ true にする
    pub fn set_learning_paused(&mut self, paused: bool) {
        if let Some(source) = &self.source {
            source.set_learning_paused(paused);
        }
    }

    /// 入力の記録の受け箱を使うか（既定はオフ。Kotlin の `recorder == null`）
    pub fn set_recording(&mut self, on: bool) {
        self.s.log.recording = on;
    }

    /// 溜まった入力の記録の出来事を取り出す
    pub fn drain_events(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.s.log.events)
    }

    pub fn is_composing(&self) -> bool {
        !self.c.units.is_empty()
            || !self.c.romaji.pending().is_empty()
            || matches!(self.phase, Phase::Emoji(_))
    }

    pub fn is_converting(&self) -> bool {
        matches!(self.phase, Phase::Converting(_))
    }

    /// 入力中の読み（綴りの途中を含む）
    pub fn composing_reading(&self) -> U16String {
        cat(&[&self.reading(), self.c.romaji.pending()])
    }

    /// カーソルの前を打ったローマ字
    pub fn composing_romaji(&self) -> U16String {
        cat(&[
            &raws(&self.c.units[..self.c.caret]),
            self.c.romaji.pending(),
        ])
    }

    /// カーソルの前の最後の 1 文字（変換中は None）
    pub fn last_typed_char(&self) -> Option<u16> {
        if self.is_converting() {
            return None;
        }
        let p = self.c.romaji.pending();
        if !p.is_empty() && !self.editing_inside() {
            return p.last().copied();
        }
        self.c.units[..self.c.caret]
            .last()
            .and_then(|u| u.text.last().copied())
    }

    /// 未確定文字列として出すもの
    pub fn composing_text(&self) -> U16String {
        match &self.phase {
            Phase::Emoji(e) => return cat(&[&e.lead, &e.query]),
            Phase::Converting(cv) => {
                return cv
                    .segs
                    .iter()
                    .flat_map(|s| s.surface().iter().copied())
                    .collect()
            }
            Phase::Typing => {}
        }
        if self.editing_inside() {
            return cat(&[
                &self.text_before_caret(),
                &texts(&self.c.units[self.c.caret..]),
            ]);
        }
        let closers = self.trailing_closers();
        let reading = self.reading();
        // 読み（綴りの途中と自動の閉じ括弧を除く）が 1 文字だけの間はライブ変換しない（本人の指示 2026-12-03）
        let long_enough = reading.len() - closers.len() >= LIVE_MIN_CHARS;
        if self.c.show_reading || !self.s.settings.live_conversion || !long_enough {
            return cat(&[&self.text_before_caret(), &closers]);
        }
        let best = self.best_for(&reading).unwrap_or(reading);
        if !best.ends_with(&closers) {
            return cat(&[&self.text_before_caret(), &closers]);
        }
        cat(&[
            &best[..best.len() - closers.len()],
            self.c.romaji.pending(),
            &closers,
        ])
    }

    // ---- 内側の見え方 ----

    pub(crate) fn reading(&self) -> U16String {
        texts(&self.c.units)
    }

    pub(crate) fn caret_inside(&self) -> bool {
        self.c.caret < self.c.units.len()
    }

    /// カーソルの後ろに、自動で入れた閉じ括弧より後ろの文字がある（途中を直している）
    pub(crate) fn editing_inside(&self) -> bool {
        self.caret_inside() && self.c.units[self.c.caret..].iter().any(|u| !u.auto_close)
    }

    fn trailing_closers(&self) -> U16String {
        if self.editing_inside() {
            Vec::new()
        } else {
            texts(&self.c.units[self.c.caret..])
        }
    }

    pub(crate) fn composing_cursor(&self) -> i32 {
        if self.is_converting() || !self.caret_inside() {
            -1
        } else if self.editing_inside() {
            self.text_before_caret().len() as i32
        } else {
            (self.composing_text().len() - self.trailing_closers().len()) as i32
        }
    }

    fn text_before_caret(&self) -> U16String {
        cat(&[
            &texts(&self.c.units[..self.c.caret]),
            self.c.romaji.pending(),
        ])
    }

    pub(crate) fn best_for(&self, r: &[u16]) -> Option<U16String> {
        if self.c.candidates_for.as_deref() == Some(r) {
            self.c.candidates.first().cloned()
        } else {
            None
        }
    }

    pub(crate) fn append_left(&mut self, text: &[u16]) {
        let left = cat(&[&self.s.left_context, text]);
        self.s.left_context = take_last(left, MAX_CONTEXT);
    }

    // ---- 入口 ----

    pub fn handle(&mut self, input: KeyInput, now_ms: i64) -> EngineResult {
        self.s.log.now = now_ms;
        if self.log_active() {
            self.log_input(&input);
        }
        let mut result = match input {
            KeyInput::SetJapanese(on) => self.set_mode(on),
            KeyInput::ToggleJapanese => {
                let on = !self.s.japanese;
                self.set_mode(on)
            }
            _ if matches!(self.phase, Phase::Emoji(_)) => self.handle_emoji(input),
            _ if self.s.japanese => self.handle_japanese(input),
            _ => self.handle_direct(input),
        };
        let view = self.prediction_view();
        result.commands.extend(view);
        result
    }

    /// アプリ側の事情（入力欄の切り替えなど）や Enter で、いま出しているものを確定させる
    pub fn commit_all(&mut self, how: &str, now_ms: i64) -> Vec<ImeCommand> {
        self.s.log.now = now_ms;
        self.commit_all_inner(how)
    }

    /// 未確定を捨てる（入力欄が閉じられたとき）
    pub fn reset(&mut self, now_ms: i64) {
        self.s.log.now = now_ms;
        self.reset_inner();
    }

    pub(crate) fn commit_all_inner(&mut self, how: &str) -> Vec<ImeCommand> {
        if let Phase::Emoji(e) = &self.phase {
            // 見えているとおり（`:` と打った名前）を確定する
            let text = self.composing_text();
            let shown = !e.matches.is_empty();
            self.log_commit(&text, how, &[], None);
            self.clear_log_input();
            self.end_emoji();
            self.append_left(&text);
            let mut out = vec![ImeCommand::Commit(text)];
            if shown {
                out.push(ImeCommand::HideCandidates);
            }
            return out;
        }
        if !self.is_composing() {
            return Vec::new();
        }
        self.flush_pending();
        // 末尾の「n」が「ん」になるなどで読みが変わったら、辞書の 1 位を取り直す（並べ替えの依頼は捨てる）
        if !self.is_converting() && !self.c.show_reading && self.s.settings.live_conversion {
            self.refresh_candidates();
        }
        let text = self.composing_text();
        let reading = self.reading();
        let was_converting = self.is_converting();
        let was_predicting = !self.c.predictions.is_empty();
        let mut live_conv = None;
        if let Phase::Converting(cv) = &self.phase {
            if let Some(src) = &self.source {
                for seg in &cv.segs {
                    if seg.user_chosen && seg.selected != 0 {
                        src.learn(&seg.reading, seg.surface());
                    }
                }
            }
            let pairs: Vec<(U16String, U16String)> = cv
                .segs
                .iter()
                .map(|s| (s.surface().to_vec(), s.reading.clone()))
                .collect();
            for (surface, r) in pairs {
                self.remember(&surface, &r, true);
            }
        } else {
            // ライブ変換のまま確定したときは、その変換の文節を覚える
            live_conv = self.conversion_of(&text);
            if let Some(conv) = &live_conv {
                for s in &conv.segments {
                    self.remember(&s.surface, &s.reading, true);
                }
            }
        }
        self.remember(&text, &reading, false);
        self.log_commit(&text, how, &reading, live_conv.as_ref());
        self.reset_inner();
        self.append_left(&text);
        let mut out = vec![ImeCommand::Commit(text)];
        if was_converting || was_predicting {
            out.push(ImeCommand::HideCandidates);
        }
        out
    }

    pub(crate) fn reset_inner(&mut self) {
        let c = &mut self.c;
        c.units.clear();
        c.caret = 0;
        c.width_base = None;
        c.romaji.clear();
        c.conversions.clear();
        c.pinned.clear();
        c.candidates.clear();
        c.candidates_for = None;
        c.pending_rerank = None;
        c.pending_prediction = None;
        c.show_reading = false;
        c.bracket_choice = None;
        c.predictions.clear();
        c.predictions_for = None;
        c.prediction_selected = -1;
        c.reconvert_original = None;
        // 文節・焦点・文節の依頼と、絵文字の名前
        self.phase = Phase::Typing;
        self.s.request_id += 1;
        self.clear_log_input();
    }

    /// 確定した表記の読みを覚える（再変換用）
    fn remember(&mut self, surface: &[u16], r: &[u16], segment: bool) {
        if !self.s.remember_readings || surface.is_empty() || r.is_empty() || surface == r {
            return;
        }
        let map = if segment {
            &mut self.s.segment_readings
        } else {
            &mut self.s.committed_readings
        };
        map.shift_remove(surface);
        map.insert(surface.to_vec(), r.to_vec());
        while map.len() > MAX_REMEMBERED {
            map.shift_remove_index(0);
        }
    }

    fn set_mode(&mut self, on: bool) -> EngineResult {
        let mut cmds = Vec::new();
        if !on || matches!(self.phase, Phase::Emoji(_)) {
            cmds.extend(self.commit_all_inner("mode"));
        }
        if self.s.japanese != on {
            self.flush_direct_word("switch");
            self.log_switch(on);
            self.s.japanese = on;
            cmds.push(ImeCommand::ModeChanged(on));
        }
        done(cmds)
    }

    /// いまの読みの文全体の変換のうち、表記が `text` のもの（無ければ接頭辞で辞書を探し直す）
    pub(crate) fn conversion_of(&self, text: &[u16]) -> Option<Conversion> {
        if let Some(c) = self.c.conversions.iter().find(|c| c.text() == text) {
            return Some(c.clone());
        }
        self.source
            .as_ref()?
            .convert_with_prefix(&self.reading(), text)
            .filter(|c| c.text() == text)
    }

    // ---- 日本語オフ ----

    /// キーはアプリへそのまま渡し、スニペットのキーが打ち終わったときだけ置き換える
    pub(crate) fn handle_direct(&mut self, input: KeyInput) -> EngineResult {
        let KeyInput::Text(c) = input else {
            self.flush_direct_word("key");
            self.s.direct_typed.clear();
            return pass();
        };
        self.log_direct_char(c);
        let prev = self.s.direct_typed.last().copied();
        self.s.direct_typed.push(c);
        if self.s.direct_typed.len() > MAX_TYPED {
            let n = self.s.direct_typed.len() - MAX_TYPED;
            self.s.direct_typed.drain(..n);
        }
        let Some((key, output)) = self
            .s
            .snippets
            .match_suffix(&self.s.direct_typed)
            .map(|(k, v)| (k.to_vec(), v.to_vec()))
        else {
            return if self.starts_emoji(c, prev) {
                self.start_emoji()
            } else {
                pass()
            };
        };
        self.s.direct_typed.clear();
        done(vec![ImeCommand::ReplaceBeforeCursor {
            expected: key[..key.len() - 1].to_vec(),
            typed: c,
            replacement: output,
        }])
    }

    // ---- 日本語入力 ----

    pub(crate) fn handle_japanese(&mut self, input: KeyInput) -> EngineResult {
        if !self.is_composing() {
            if let KeyInput::Text(c) = input {
                if self.starts_emoji(c, self.s.left_context.last().copied()) {
                    return self.start_emoji();
                }
            } else {
                // 未確定がないときは、文字以外はアプリの通常動作に任せる
                return pass();
            }
        }
        if self.is_converting() {
            return self.handle_converting(input);
        }
        let mut cmds = Vec::new();
        // 空の括弧の対で Space（↓）・Shift+Space（↑）を押すと、別の括弧の対に替える
        let pair = self.empty_auto_pair();
        let n = brackets::PAIRS.len() as i32;
        if let Some(p) = pair {
            if matches!(
                input,
                KeyInput::Space | KeyInput::Down | KeyInput::ShiftSpace | KeyInput::Up
            ) {
                let step = if matches!(input, KeyInput::ShiftSpace | KeyInput::Up) {
                    -1
                } else {
                    1
                };
                let choice = ((p as i32 + step + n) % n) as usize;
                self.c.bracket_choice = Some(choice);
                self.set_pair(choice);
                return done(vec![
                    ImeCommand::compose_at(self.composing_text(), self.composing_cursor()),
                    ImeCommand::show(
                        brackets::PAIRS.iter().map(|p| u16s(p)).collect(),
                        choice as i32,
                    ),
                ]);
            }
        }
        if self.c.bracket_choice.is_some() {
            if let KeyInput::SelectCandidate(i) = input {
                if pair.is_some() && (0..n).contains(&i) {
                    self.set_pair(i as usize);
                    self.c.bracket_choice = None;
                    return done(vec![
                        ImeCommand::compose_at(self.composing_text(), self.composing_cursor()),
                        ImeCommand::HideCandidates,
                    ]);
                }
            }
            // ほかのキーで、いまの括弧に決めて、そのキーをふつうに処理する（候補の窓は閉じる）
            self.c.bracket_choice = None;
            let rest = self.handle_japanese(input);
            let mut out = vec![ImeCommand::HideCandidates];
            out.extend(rest.commands);
            return EngineResult::new(out, rest.consumed);
        }
        match input {
            KeyInput::Text(c) => {
                self.c.show_reading = false;
                self.c.width_base = None;
                self.type_char(c);
                if !self.caret_inside() {
                    if let Some(out) = self.expand_snippet() {
                        return done(out);
                    }
                }
            }
            KeyInput::Backspace => {
                self.c.show_reading = false;
                self.c.width_base = None;
                self.delete_last();
            }
            KeyInput::ReplaceLast { text, count } => {
                // 消してから打ち直すと、入力中の文字が一瞬空になってアプリとずれるので、読みの中で置き換える
                self.c.show_reading = false;
                self.c.width_base = None;
                self.flush_pending();
                for _ in 0..count.max(0) {
                    self.delete_last();
                }
                for c in text {
                    self.type_char(c);
                }
            }
            KeyInput::DeleteForward => {
                self.c.width_base = None;
                self.delete_forward();
            }
            KeyInput::Left | KeyInput::Right | KeyInput::Home | KeyInput::End => {
                self.c.width_base = None;
                self.move_caret(&input);
                self.c.show_reading = false;
            }
            KeyInput::Enter => {
                let sel = self.c.prediction_selected;
                if sel >= 0 && (sel as usize) < self.c.predictions.len() {
                    return self.commit_prediction(sel as usize);
                }
                return done(self.commit_all_inner("enter"));
            }
            KeyInput::Tab => {
                if self.c.predictions.is_empty() {
                    return EngineResult::new(self.commit_all_inner("other"), false);
                }
                let n = self.c.predictions.len() as i32;
                self.c.prediction_selected = (self.c.prediction_selected + 1) % n;
                return done(vec![self.prediction_candidates(self.c.prediction_selected)]);
            }
            KeyInput::Escape => {
                self.log_cancel("esc");
                self.reset_inner();
                return done(vec![ImeCommand::compose(Vec::new())]);
            }
            KeyInput::Space | KeyInput::Down | KeyInput::ShiftSpace | KeyInput::Up => {
                cmds.extend(self.start_conversion());
                if matches!(input, KeyInput::ShiftSpace | KeyInput::Up) {
                    if let Phase::Converting(cv) = &mut self.phase {
                        let first = &mut cv.segs[0];
                        first.selected = first.candidates.len() - 1;
                    }
                }
                cmds.extend(self.conversion_view());
                return done(cmds);
            }
            KeyInput::ShiftLeft | KeyInput::ShiftRight => {
                cmds.extend(self.start_conversion());
                if self.is_converting() {
                    cmds.extend(self.resize(if input == KeyInput::ShiftLeft { -1 } else { 1 }));
                }
                cmds.extend(self.conversion_view());
                return done(cmds);
            }
            KeyInput::ConvertWidth(t) => self.convert_width(t),
            KeyInput::SelectCandidate(i) => {
                if i >= 0 && (i as usize) < self.c.predictions.len() {
                    return self.commit_prediction(i as usize);
                }
                return done(Vec::new());
            }
            KeyInput::Other => return EngineResult::new(self.commit_all_inner("other"), false),
            KeyInput::SetJapanese(_) | KeyInput::ToggleJapanese => unreachable!("handle で扱う"),
        }
        if !self.is_composing() {
            cmds.push(ImeCommand::compose(Vec::new()));
            return done(cmds);
        }
        // ライブ変換を切っているときは、打つたびに候補を作らない（Space を押したときに作る）
        if !self.c.show_reading && !self.editing_inside() && self.s.settings.live_conversion {
            cmds.extend(self.refresh_candidates());
        }
        cmds.push(ImeCommand::compose_at(
            self.composing_text(),
            self.composing_cursor(),
        ));
        done(cmds)
    }

    /// 入力中のカーソル移動。綴りの途中は確定させ、単位を 1 文字ずつに分けて文字単位で動かす
    fn move_caret(&mut self, input: &KeyInput) {
        self.flush_pending();
        self.split_units();
        let caret = self.c.caret as i64;
        let len = self.c.units.len() as i64;
        let next = match input {
            KeyInput::Left => caret - 1,
            KeyInput::Right => caret + 1,
            KeyInput::Home => 0,
            _ => len,
        };
        self.c.caret = next.clamp(0, len) as usize;
    }

    /// 「きゃ」のような複数文字の単位を 1 文字ずつに分ける
    fn split_units(&mut self) {
        if self.c.units.iter().all(|u| u.text.len() <= 1) {
            return;
        }
        let before: usize = self.c.units[..self.c.caret]
            .iter()
            .map(|u| u.text.len())
            .sum();
        let split: Vec<KanaUnit> = self
            .c
            .units
            .iter()
            .flat_map(|u| {
                if u.text.len() <= 1 {
                    vec![u.clone()]
                } else {
                    u.text
                        .iter()
                        .map(|&c| KanaUnit::new(vec![c], raw_of(&[c])))
                        .collect()
                }
            })
            .collect();
        self.c.units = split;
        self.c.caret = before;
    }

    fn delete_forward(&mut self) {
        if !self.c.romaji.pending().is_empty() || self.c.caret >= self.c.units.len() {
            return;
        }
        let caret = self.c.caret;
        if self.c.units[caret].text.len() > 1 {
            let rest = self.c.units[caret].text[1..].to_vec();
            let raw = raw_of(&rest);
            self.c.units[caret] = KanaUnit::new(rest, raw);
        } else {
            self.c.units.remove(caret);
        }
    }

    /// 読みが変わっていたら辞書で候補を取り直し、並べ替えを頼む
    pub(crate) fn refresh_candidates(&mut self) -> Vec<ImeCommand> {
        let Some(source) = self.source.clone() else {
            return Vec::new();
        };
        let r = self.reading();
        if self.c.candidates_for.as_deref() == Some(&r[..]) {
            return Vec::new();
        }
        self.c.candidates_for = Some(r.clone());
        self.c.zenz_top = None;
        let count = self.s.settings.candidate_count;
        self.c.conversions = if r.is_empty() {
            Vec::new()
        } else {
            source.convert(&r, count)
        };
        self.c.pinned = if r.is_empty() {
            Vec::new()
        } else {
            source.pinned(&r)
        };
        let mut from_dictionary: Vec<U16String> =
            self.c.conversions.iter().map(|c| c.text()).collect();
        if from_dictionary.is_empty() && !r.is_empty() {
            from_dictionary.push(r.clone());
        }
        self.c.candidates = distinct(
            self.c
                .pinned
                .iter()
                .cloned()
                .chain(from_dictionary.iter().cloned()),
        );
        self.s.request_id += 1;
        self.c.pending_rerank = None;
        if from_dictionary.len() < 2 {
            return Vec::new();
        }
        // 1 位に、利用者が選び直して覚えた語（2 文字以上の読み）が入っていれば、言語モデルで動かさない
        if let Some(top) = self.c.conversions.first() {
            if top
                .segments
                .iter()
                .any(|s| s.reading.len() >= 2 && source.is_learned(&s.reading, &s.surface))
            {
                return Vec::new();
            }
            // 1 位が打ち間違いを直した変換なら、言語モデルに回さない
            if top.corrected {
                return Vec::new();
            }
        }
        let key = RerankKey {
            left: self.s.left_context.clone(),
            reading: r.clone(),
            candidates: from_dictionary.clone(),
            right: self.s.right_context.clone(),
        };
        if let Some(cached) = self.s.rerank_cache.get(&key).cloned() {
            self.c.candidates =
                distinct(self.c.pinned.iter().cloned().chain(cached.iter().cloned()));
            self.c.zenz_reading = r;
            self.c.zenz_top = cached.first().cloned();
            return Vec::new();
        }
        let left = self.s.left_context.clone();
        vec![self.rerank_request(left, r, from_dictionary, true)]
    }

    pub(crate) fn rerank_request(
        &mut self,
        left: U16String,
        reading: U16String,
        candidates: Vec<U16String>,
        sentence: bool,
    ) -> ImeCommand {
        let id = self.s.request_id;
        let right = self.s.right_context.clone();
        self.c.pending_rerank = Some((
            id,
            RerankKey {
                left: left.clone(),
                reading: reading.clone(),
                candidates: candidates.clone(),
                right: right.clone(),
            },
        ));
        ImeCommand::RequestRerank {
            id,
            left_context: left,
            reading,
            candidates,
            right_context: right,
            sentence,
        }
    }

    /// 並べ替えの結果。古い要求の結果なら何もしない
    pub fn on_reranked(&mut self, id: i64, ranked: Vec<U16String>, now_ms: i64) -> Vec<ImeCommand> {
        self.s.log.now = now_ms;
        if id != self.s.request_id || ranked.is_empty() {
            return Vec::new();
        }
        if let Some((pid, key)) = self.c.pending_rerank.take() {
            if pid == id {
                self.s.rerank_cache.put(key, ranked.clone());
            }
        }
        if let Phase::Converting(cv) = &self.phase {
            if let Some(sr) = cv.seg_rerank.as_ref().filter(|sr| sr.id == id) {
                let (index, prefix, suffix) = (sr.index, sr.prefix.clone(), sr.suffix.clone());
                return if self.apply_segment_ranking(index, &prefix, &suffix, &ranked) {
                    self.conversion_view()
                } else {
                    Vec::new()
                };
            }
            return Vec::new();
        }
        self.c.zenz_reading = self.reading();
        self.c.zenz_top = ranked.first().cloned();
        self.c.candidates = distinct(self.c.pinned.iter().cloned().chain(ranked));
        // カーソルが未確定文字列の途中にあるあいだは、かなで出しているので見た目は変わらない
        if self.editing_inside() {
            return Vec::new();
        }
        vec![ImeCommand::compose_at(
            self.composing_text(),
            self.composing_cursor(),
        )]
    }

    // ---- 文字を打つ ----

    pub(crate) fn insert_units(&mut self, list: Vec<KanaUnit>) {
        let n = list.len();
        let caret = self.c.caret;
        self.c.units.splice(caret..caret, list);
        self.c.caret += n;
    }

    pub(crate) fn flush_pending(&mut self) {
        let units = self.c.romaji.flush();
        self.insert_units(units);
    }

    pub(crate) fn type_char(&mut self, c: u16) {
        let romaji_input = (0x61..=0x7A).contains(&c)
            || (c == b'\'' as u16 && self.c.romaji.pending() == [b'n' as u16]);
        if romaji_input {
            let units = self.c.romaji.feed(c);
            self.insert_units(units);
            return;
        }
        self.flush_pending();
        let p = &self.s.settings.punctuation;
        let text: U16String = match c {
            0x2C => vec![p.first().copied().unwrap_or(0x3001)],
            0x2E => vec![p.get(1).copied().unwrap_or(0x3002)],
            _ => match punctuation_of(c) {
                Some(s) => u16s(s),
                None if self.s.settings.full_width_symbols => width::to_full_width_ascii(&[c]),
                None => vec![c],
            },
        };
        // 自動で入れた閉じ括弧と同じものを打ったら、入れずにその後ろへ進む
        let caret = self.c.caret;
        if caret < self.c.units.len()
            && self.c.units[caret].auto_close
            && self.c.units[caret].text == text
        {
            self.c.units[caret].auto_close = false;
            self.c.caret += 1;
            return;
        }
        let closer = if self.s.settings.pair_brackets {
            brackets::closer_of(&text)
        } else {
            None
        };
        self.insert_units(vec![KanaUnit::new(text, vec![c])]);
        // 開き括弧なら閉じ括弧も入れ、カーソルを中に置く
        if let Some(closer) = closer {
            let raw = raw_of(&closer);
            let caret = self.c.caret;
            self.c.units.insert(
                caret,
                KanaUnit {
                    text: closer,
                    raw,
                    auto_close: true,
                },
            );
        }
    }

    /// 入力中の読みが、自動で入れた空の括弧の対だけなら、その `PAIRS` の位置
    fn empty_auto_pair(&self) -> Option<usize> {
        let u = &self.c.units;
        if u.len() != 2
            || self.c.caret != 1
            || !self.c.romaji.pending().is_empty()
            || !u[1].auto_close
        {
            return None;
        }
        let i = brackets::pair_index(&cat(&[&u[0].text, &u[1].text]));
        (i >= 0).then_some(i as usize)
    }

    fn set_pair(&mut self, index: usize) {
        let p = u16s(brackets::PAIRS[index]);
        self.c.units[0] = KanaUnit::new(vec![p[0]], raw_of(&[p[0]]));
        self.c.units[1] = KanaUnit {
            text: vec![p[1]],
            raw: raw_of(&[p[1]]),
            auto_close: true,
        };
    }

    /// カーソルの前の 1 文字（綴りの途中なら 1 字）を消す
    fn delete_last(&mut self) {
        if self.c.romaji.delete_last() {
            return;
        }
        let caret = self.c.caret;
        if caret == 0 {
            return;
        }
        // 開き括弧を消すとき、すぐ後ろが自動で入れた閉じ括弧なら一緒に消す
        if caret < self.c.units.len()
            && self.c.units[caret].auto_close
            && brackets::closer_of(&self.c.units[caret - 1].text).as_deref()
                == Some(&self.c.units[caret].text[..])
        {
            self.c.units.remove(caret);
        }
        let last = self.c.units.remove(caret - 1);
        self.c.caret -= 1;
        if last.text.len() > 1 {
            // 「きゃ」の「ゃ」だけ消したときなど。残りの綴りは逆引きで作り直す
            let rest = last.text[..last.text.len() - 1].to_vec();
            let raw = raw_of(&rest);
            self.insert_units(vec![KanaUnit::new(rest, raw)]);
        }
    }

    pub(crate) fn convert_width(&mut self, target: WidthTarget) {
        self.flush_pending();
        let base = match &self.c.width_base {
            Some(b) => b.clone(),
            None => {
                self.c.last_width = None;
                (self.reading(), raws(&self.c.units))
            }
        };
        self.c.width_base = Some(base.clone());
        let (kana, raw) = base;
        // 英字（全角・半角）にしたあとの F8 は半角カナではなく半角英字（MS-IME と同じ）
        let target = if target == WidthTarget::HalfKatakana
            && matches!(
                self.c.last_width,
                Some(WidthTarget::FullAlnum | WidthTarget::HalfAlnum)
            ) {
            WidthTarget::HalfAlnum
        } else {
            target
        };
        self.c.last_width = Some(target);
        let text = match target {
            WidthTarget::Hiragana => width::to_hiragana(&kana),
            WidthTarget::Katakana => width::to_katakana(&kana),
            WidthTarget::HalfKatakana => width::to_half_width_katakana(&kana),
            WidthTarget::FullAlnum => width::to_full_width_ascii(&raw),
            WidthTarget::HalfAlnum => raw.clone(),
        };
        self.c.units = vec![KanaUnit::new(text, raw)];
        self.c.caret = self.c.units.len();
        self.c.show_reading = true;
    }

    /// 打った文字（綴りの途中を含む）の末尾がスニペットのキーなら、キーの分を未確定から外し、
    /// それより前の未確定を確定してから出力を確定する
    pub(crate) fn expand_snippet(&mut self) -> Option<Vec<ImeCommand>> {
        if self.s.snippets.is_empty() {
            return None;
        }
        let typed = cat(&[&raws(&self.c.units), self.c.romaji.pending()]);
        let (key, output) = self
            .s
            .snippets
            .match_suffix(&typed)
            .map(|(k, v)| (k.to_vec(), v.to_vec()))?;
        // キーの文字が、綴りの途中と末尾の単位にちょうど収まるか確かめる
        let mut rest = key.len();
        let from_pending = rest.min(self.c.romaji.pending().len());
        rest -= from_pending;
        let mut unit_count = 0;
        while rest > 0 {
            let len = self.c.units.len();
            if unit_count >= len {
                return None;
            }
            let u = &self.c.units[len - 1 - unit_count];
            if u.raw.len() > rest {
                return None;
            }
            rest -= u.raw.len();
            unit_count += 1;
        }
        self.c.romaji.drop_last(from_pending);
        let keep = self.c.units.len() - unit_count;
        self.c.units.truncate(keep);
        self.c.caret = self.c.units.len();
        let mut cmds = Vec::new();
        self.c.candidates_for = None;
        if self.is_composing() {
            cmds.extend(self.commit_all_inner("snippet"));
        } else {
            self.reset_inner();
        }
        cmds.push(ImeCommand::Commit(output.clone()));
        self.append_left(&output);
        Some(cmds)
    }
}
