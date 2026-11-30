//! 声のコマンド（Kotlin の `VoiceCommand`）。1 回の録音の中で、前後に間（無音）がある短い区切りが、
//! まるごとコマンドの言葉と一致したときだけ働く

use crate::pause::PauseSplitter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceCommand {
    /// 入力欄の送信。取り消せないので、録音の最後の区切りのときだけ
    Send,
    /// 次の入力欄へ
    Next,
    /// 聞き続けるモードを終える
    Stop,
    /// 直前に音声で入れた文を消す
    Undo,
    /// 入力欄の文字を全部消す
    Clear,
}

/// 前後の間がこれ以上ある区切りだけをコマンドとして見る
pub const PAUSE_MS: i32 = 600;
/// コマンドとして見る区切りの長さ（話している部分）
pub const MIN_SPEECH_MS: i32 = 250;
pub const MAX_SPEECH_MS: i32 = 2000;

const MAX_LENGTH: usize = 12;
const IGNORED: [char; 14] = ['、', '。', '，', '．', ',', '.', '!', '！', '?', '？', ' ', '　', '「', '」'];
const POLITE: [&str; 4] = ["お願いします", "おねがいします", "ください", "下さい"];

impl VoiceCommand {
    /// 宣言の順（`match` は先に当たったものを返す）
    pub const ALL: [VoiceCommand; 5] = [VoiceCommand::Send, VoiceCommand::Next, VoiceCommand::Stop, VoiceCommand::Undo, VoiceCommand::Clear];

    pub fn name(self) -> &'static str {
        match self {
            VoiceCommand::Send => "SEND",
            VoiceCommand::Next => "NEXT",
            VoiceCommand::Stop => "STOP",
            VoiceCommand::Undo => "UNDO",
            VoiceCommand::Clear => "CLEAR",
        }
    }

    /// 録音の最後の区切りのときだけ働くか
    pub fn last_only(self) -> bool {
        !matches!(self, VoiceCommand::Undo)
    }

    pub fn words(self) -> &'static [&'static str] {
        match self {
            VoiceCommand::Send => &["送信して", "送信", "送信する", "そうしんして", "ソウシンシテ", "送って"],
            VoiceCommand::Next => &["次へ", "つぎへ", "次の欄", "次の入力欄"],
            VoiceCommand::Stop => &["止めて", "とめて", "ストップ", "停止", "音声入力を停止", "聞き取りを停止"],
            VoiceCommand::Undo => &["取り消して", "取り消し", "とりけして", "元に戻して", "もとにもどして", "今のを消して", "それを削除"],
            VoiceCommand::Clear => &["全部消して", "全て消して", "すべて消して", "すべて消去", "全て消去", "すべて消去して", "全部消去して"],
        }
    }

    /// 区切りの文字が、まるごとコマンドの言葉か（句読点・空白は見ない）。違えば `None`。長さは Java と同じ UTF-16 の単位で数える
    pub fn matching(text: &str) -> Option<VoiceCommand> {
        let mut t: Vec<char> = text.chars().filter(|c| !IGNORED.contains(c)).collect();
        let len16 = |t: &[char]| t.iter().map(|c| c.len_utf16()).sum::<usize>();
        // 丁寧な言い方（「送信してください」「止めてお願いします」）も同じに扱う
        for suffix in POLITE {
            let s: Vec<char> = suffix.chars().collect();
            if len16(&t) > len16(&s) && t.ends_with(&s) {
                t.truncate(t.len() - s.len());
            }
        }
        if t.is_empty() || len16(&t) > MAX_LENGTH {
            return None;
        }
        let t: String = t.into_iter().collect();
        VoiceCommand::ALL.into_iter().find(|c| c.words().contains(&t.as_str()))
    }

    /// 聞き続けるモードのひと区切りが、声のコマンドかもしれないか（話している部分が 1 つだけで、短い）
    pub fn is_candidate(pcm: &[f32], sample_rate: u32) -> bool {
        let spans = PauseSplitter::split(pcm, sample_rate, PAUSE_MS, MIN_SPEECH_MS);
        spans.len() == 1 && spans[0].length() as i64 * 1000 / sample_rate as i64 <= MAX_SPEECH_MS as i64
    }
}
