//! エンジンの入出力の型（Kotlin の `KeyInput`・`ImeCommand`・`EngineSettings`・`CandidateSource` を 1:1 で写す）。
//! 文字列はすべて UTF-16 の単位（[`U16String`]）。長さ・カーソル・文節の長さも UTF-16 の単位

use kanade_text::U16String;

/// F6〜F10 に相当する変換先（並びは Kotlin の `ordinal` と同じ）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WidthTarget {
    Hiragana,
    Katakana,
    HalfKatakana,
    FullAlnum,
    HalfAlnum,
}

impl WidthTarget {
    pub const ALL: [WidthTarget; 5] = [
        WidthTarget::Hiragana,
        WidthTarget::Katakana,
        WidthTarget::HalfKatakana,
        WidthTarget::FullAlnum,
        WidthTarget::HalfAlnum,
    ];
}

/// キーの写しの後の入力（Kotlin の `KeyInput`）
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyInput {
    /// 印字できる文字の UTF-16 の 1 単位（代用対の片割れが来うる。共通試験の外）
    Text(u16),
    Backspace,
    Enter,
    Space,
    ShiftSpace,
    Escape,
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    DeleteForward,
    ShiftLeft,
    ShiftRight,
    SelectCandidate(i32),
    SetJapanese(bool),
    ToggleJapanese,
    ConvertWidth(WidthTarget),
    /// 入力中の読みの、カーソルの前の `count` 文字を `text` に置き換える
    ReplaceLast {
        text: U16String,
        count: i32,
    },
    Other,
}

/// IME がアプリへ行う操作（Kotlin の `ImeCommand`）
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeCommand {
    /// `cursor`・`focused` の -1 は Kotlin と同じ（末尾・変換中でない）
    SetComposing {
        text: U16String,
        segment_lengths: Vec<i32>,
        focused: i32,
        cursor: i32,
    },
    Commit(U16String),
    ModeChanged(bool),
    ShowCandidates {
        candidates: Vec<U16String>,
        selected: i32,
        anchor_offset: i32,
        labels: Vec<Option<U16String>>,
        prediction: bool,
    },
    ReplaceBeforeCursor {
        expected: U16String,
        typed: u16,
        replacement: U16String,
    },
    HideCandidates,
    RequestRerank {
        id: i64,
        left_context: U16String,
        reading: U16String,
        candidates: Vec<U16String>,
        right_context: U16String,
        sentence: bool,
    },
    RequestPredictionRank {
        id: i64,
        left_context: U16String,
        items: Vec<(U16String, U16String)>,
    },
}

impl ImeCommand {
    /// `SetComposing(text)`（ほかの欄は既定）
    pub fn compose(text: U16String) -> ImeCommand {
        ImeCommand::compose_at(text, -1)
    }

    pub fn compose_at(text: U16String, cursor: i32) -> ImeCommand {
        ImeCommand::SetComposing {
            text,
            segment_lengths: Vec::new(),
            focused: -1,
            cursor,
        }
    }

    /// `ShowCandidates(candidates, selected)`（ほかの欄は既定）
    pub fn show(candidates: Vec<U16String>, selected: i32) -> ImeCommand {
        ImeCommand::ShowCandidates {
            candidates,
            selected,
            anchor_offset: 0,
            labels: Vec::new(),
            prediction: false,
        }
    }
}

/// `consumed` が false なら、キーを IME で止めずにアプリへ渡す
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineResult {
    pub commands: Vec<ImeCommand>,
    pub consumed: bool,
}

impl EngineResult {
    pub fn new(commands: Vec<ImeCommand>, consumed: bool) -> Self {
        EngineResult { commands, consumed }
    }
}

/// 設定（Kotlin の `EngineSettings`。既定値も同じ）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineSettings {
    pub full_width_symbols: bool,
    pub live_conversion: bool,
    pub candidate_count: i32,
    pub punctuation: U16String,
    pub pair_brackets: bool,
    pub prediction: bool,
    pub prediction_count: i32,
    pub emoji_shortcodes: bool,
    pub emoji_prefix: u16,
    pub emoji_prefix_twice: bool,
}

impl Default for EngineSettings {
    fn default() -> Self {
        EngineSettings {
            full_width_symbols: true,
            live_conversion: true,
            candidate_count: 10,
            punctuation: kanade_text::u16s("、。"),
            pair_brackets: true,
            prediction: false,
            prediction_count: 5,
            emoji_shortcodes: true,
            emoji_prefix: b':' as u16,
            emoji_prefix_twice: false,
        }
    }
}

/// ASCII の英数字か（Kotlin の `isLetterOrDigit` を ASCII に限ったもの）
pub(crate) fn is_ascii_alnum(c: u16) -> bool {
    c < 0x80 && (c as u8).is_ascii_alphanumeric()
}

impl EngineSettings {
    /// 入り口に使える文字: ASCII の記号のうち、名前に使う文字（`_` `+` `-`）とローマ字の `'` を除いたもの
    pub fn is_emoji_prefix(c: u16) -> bool {
        (0x21..=0x7E).contains(&c)
            && !is_ascii_alnum(c)
            && !kanade_dict::emoji::is_name_char(c)
            && c != b'\'' as u16
    }

    /// 使える入り口の文字（`emoji_prefix` が使えなければ `:`）
    pub fn emoji_lead_char(&self) -> u16 {
        if Self::is_emoji_prefix(self.emoji_prefix) {
            self.emoji_prefix
        } else {
            b':' as u16
        }
    }
}

/// 文節（読みと、いま選んでいる表記）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub reading: U16String,
    pub surface: U16String,
}

/// 文全体の変換結果。`corrected` は打ち間違いを直した読みの変換（言語モデルに回さない）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub segments: Vec<Segment>,
    pub corrected: bool,
}

impl Conversion {
    pub fn new(segments: Vec<Segment>) -> Self {
        Conversion {
            segments,
            corrected: false,
        }
    }

    pub fn text(&self) -> U16String {
        self.segments
            .iter()
            .flat_map(|s| s.surface.iter().copied())
            .collect()
    }
}

/// かな漢字変換の候補を出すもの（Kotlin の `CandidateSource`）。`learn` も `&self`（中で錠）。
/// 並べ替えのスレッド（フェーズ 3）が同じ辞書の `convert_with_prefix` を呼べるよう `Send + Sync`
pub trait CandidateSource: Send + Sync {
    /// 文全体の変換の N-best（よい順）
    fn convert(&self, reading: &[u16], n: i32) -> Vec<Conversion>;
    /// `reading` を 1 文節としたときの候補
    fn segment_candidates(&self, reading: &[u16], n: i32) -> Vec<U16String>;
    fn pinned(&self, _reading: &[u16]) -> Vec<U16String> {
        Vec::new()
    }
    fn label_for(&self, _reading: &[u16], _candidate: &[u16]) -> Option<U16String> {
        None
    }
    fn learn(&self, _reading: &[u16], _surface: &[u16]) {}
    /// 学習しないよう求める入力欄にいるあいだ true にする（その間の `learn` は何も覚えない）
    fn set_learning_paused(&self, _paused: bool) {}
    /// 予測の候補を、予測した読みとの組で（読みが分からなければ空）
    fn predict_with_readings(&self, _reading: &[u16], _n: i32) -> Vec<(U16String, U16String)> {
        Vec::new()
    }
    fn convert_with_prefix(&self, _reading: &[u16], _prefix: &[u16]) -> Option<Conversion> {
        None
    }
    /// `reading` を表記 `text` にする変換の辞書のコスト（小さいほど辞書が推す）。分からなければ `None`
    fn cost(&self, _reading: &[u16], _text: &[u16]) -> Option<i32> {
        None
    }
    fn reverse_reading(&self, _text: &[u16]) -> Option<U16String> {
        None
    }
    fn is_learned(&self, _reading: &[u16], _surface: &[u16]) -> bool {
        false
    }
}
