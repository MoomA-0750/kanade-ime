//! 話して入れる句読点・記号（Kotlin の `SpokenPunctuation`）。「くてん」→「。」、「かいぎょう」→ 改行 など。
//! UTF-16 の単位で扱う（Kotlin の `String` の添字・長さ・`Char` の判定と同じにするため）。
//!
//! 表は「言い方 出力」の行（[`SpokenPunctuation::parse`]）。言い方の先頭に「|」を付けたものは、文の切れ目で言ったときだけ記号にする

use crate::jchar;
use kanade_text::{u16s, U16String};
use std::sync::OnceLock;

struct Word {
    text: U16String,
    output: U16String,
    boundary_only: bool,
}

pub struct SpokenPunctuation {
    /// 長いものを先に見る（同じ長さは表の順）
    words: Vec<Word>,
}

fn c(ch: char) -> u16 {
    debug_assert!((ch as u32) < 0x10000);
    ch as u16
}

fn is_auto_punct(x: u16) -> bool {
    matches!(x, 0x3001 | 0x3002 | 0xFF0C | 0xFF0E | 0x2C | 0x2E | 0x3F | 0xFF1F | 0x21 | 0xFF01)
}

/// 自動の句読点を切ったときに捨てるもの（疑問符・感嘆符は文の意味が変わるので残す）
fn is_strippable(x: u16) -> bool {
    matches!(x, 0x3001 | 0x3002 | 0xFF0C | 0xFF0E | 0x2C | 0x2E)
}

fn is_kanji(x: u16) -> bool {
    (0x4E00..=0x9FFF).contains(&x) || (0x3400..=0x4DBF).contains(&x) || x == 0x3005
}

const SENTENCE_ENDINGS: [&str; 12] = ["です", "ます", "でした", "ました", "ません", "でしょう", "ましょう", "だ", "った", "した", "ね", "よ"];

impl SpokenPunctuation {
    pub fn new(entries: Vec<(U16String, U16String)>) -> Self {
        let mut words: Vec<Word> = entries
            .into_iter()
            .filter_map(|(key, out)| {
                let boundary = key.first() == Some(&c('|'));
                let text = if boundary { key[1..].to_vec() } else { key };
                if text.is_empty() {
                    None
                } else {
                    Some(Word { text, output: out, boundary_only: boundary })
                }
            })
            .collect();
        words.sort_by_key(|w| std::cmp::Reverse(w.text.len()));
        SpokenPunctuation { words }
    }

    /// 「言い方 出力」の行を読む（ユーザー辞書と同じ形。# の行は飛ばす）
    pub fn parse(text: &str) -> Vec<(U16String, U16String)> {
        kanade_dict::parse_pairs(text)
    }

    pub fn from_text(text: &str) -> Self {
        Self::new(Self::parse(text))
    }

    /// 既定の表
    pub fn default_table() -> &'static SpokenPunctuation {
        static T: OnceLock<SpokenPunctuation> = OnceLock::new();
        T.get_or_init(|| SpokenPunctuation::from_text(&default_text()))
    }

    /// 「かっこいい」「かっこよく」の「かっこ」は記号にしない
    fn is_other_word(text: &[u16], at: usize, word: &[u16]) -> bool {
        if word != u16s("かっこ").as_slice() && word != u16s("カッコ").as_slice() {
            return false;
        }
        match text.get(at + word.len()) {
            Some(&n) => [c('い'), c('イ'), c('よ'), c('ヨ'), c('良')].contains(&n),
            None => false,
        }
    }

    /// `at` から始まる `w` が文の切れ目にあるか（後ろが文の終わり・句読点・空白。1 文字の漢字なら、前が漢字・数字でない）
    fn at_boundary(text: &[u16], at: usize, w: &Word) -> bool {
        if let Some(&next) = text.get(at + w.text.len()) {
            if !is_auto_punct(next) && !jchar::is_whitespace(next) {
                return false;
            }
        }
        if w.text.len() == 1 {
            if let Some(&prev) = at.checked_sub(1).and_then(|p| text.get(p)) {
                // 「100点」「日本丸」の「点」「丸」は言葉
                if jchar::is_digit(prev) || (0xFF10..=0xFF19).contains(&prev) || is_kanji(prev) {
                    return false;
                }
            }
        }
        true
    }

    fn match_at(&self, text: &[u16], i: usize) -> Option<&Word> {
        self.words.iter().find(|w| {
            text[i..].starts_with(&w.text) && !Self::is_other_word(text, i, &w.text) && (!w.boundary_only || Self::at_boundary(text, i, w))
        })
    }

    /// 話した記号を置き換える。`auto_punctuation` が false なら、認識が自分で付けた句読点（、。など）は捨てる（話して入れた記号は残す）
    pub fn apply_u16(&self, text: &[u16], auto_punctuation: bool) -> U16String {
        let mut out: U16String = Vec::new();
        let mut i = 0;
        while i < text.len() {
            let Some(hit) = self.match_at(text, i) else {
                let ch = text[i];
                if auto_punctuation || !is_strippable(ch) {
                    out.push(ch);
                }
                i += 1;
                continue;
            };
            // 文の終わりの形（です・ます・た）の直後の「てん」は、「くてん」の「く」が落ちたものとみる
            let symbol: &[u16] = if hit.boundary_only && hit.output == [c('、')] && ends_sentence(&out) { &[0x3002] } else { &hit.output };
            // 認識が言葉の前に付けた句読点や空白は、話した記号に置き換える
            if [c('。'), c('、'), c('？'), c('！'), 0x0A].contains(&symbol[0]) {
                while let Some(&l) = out.last() {
                    if is_auto_punct(l) || l == 0x20 || l == 0x3000 {
                        out.pop();
                    } else {
                        break;
                    }
                }
            }
            out.extend_from_slice(symbol);
            i += hit.text.len();
            // 言葉の後ろに認識が付けた句読点・空白は捨てる
            while i < text.len() && (is_auto_punct(text[i]) || text[i] == 0x20 || text[i] == 0x3000) {
                i += 1;
            }
        }
        out
    }

    pub fn apply(&self, text: &str, auto_punctuation: bool) -> String {
        String::from_utf16_lossy(&self.apply_u16(&u16s(text), auto_punctuation))
    }
}

/// `text` の終わり（句読点・空白を除く）が文の終わりの形か
fn ends_sentence(text: &[u16]) -> bool {
    let mut end = text.len();
    while end > 0 && (is_auto_punct(text[end - 1]) || jchar::is_whitespace(text[end - 1])) {
        end -= 1;
    }
    let t = &text[..end];
    SENTENCE_ENDINGS.iter().any(|e| t.ends_with(&u16s(e)))
}

/// 既定の表の文面（Kotlin の `DEFAULT_TEXT`）。各社の音声入力の言い方（Windows・Pixel・iPhone）にならう。
/// 「|」付きは文の切れ目だけ
pub fn default_text() -> String {
    let mut s = String::new();
    s.push_str("# 言い方 出力（\\n は改行）。言い方の先頭の | は、文の切れ目で言ったときだけ記号にする印\n");
    let mut add = |out: &str, keys: &[&str]| {
        for k in keys {
            s.push_str(k);
            s.push(' ');
            s.push_str(out);
            s.push('\n');
        }
    };
    add("」", &["かぎかっことじ", "カギカッコトジ", "鍵括弧閉じ", "かぎかっこ閉じ", "カギカッコ閉じ", "かぎ括弧閉じ", "閉じかぎかっこ", "とじかぎかっこ", "かぎかっこ閉じる"]);
    add("「", &["かぎかっこ", "カギカッコ", "鍵括弧", "かぎ括弧", "かぎかっこ開く", "かぎかっこひらく"]);
    add("』", &["にじゅうかぎかっことじ", "二重かぎかっこ閉じ", "二重鍵括弧閉じ", "二重かぎ括弧閉じ"]);
    add("『", &["にじゅうかぎかっこ", "二重かぎかっこ", "二重鍵括弧", "二重かぎ括弧"]);
    add("）", &["かっことじ", "カッコトジ", "括弧閉じ", "かっこ閉じ", "カッコ閉じ", "閉じかっこ", "とじかっこ", "かっこ閉じる"]);
    add("（", &["かっこひらく", "かっこ開く", "括弧開く", "カッコ開く", "かっこ", "カッコ", "括弧"]);
    add("。", &["くてん", "クテン", "句点"]);
    add("。", &["|まる", "|マル", "|丸", "|九点", "|苦点", "|区点", "|句てん", "|9点", "|９点"]);
    add("、", &["とうてん", "トウテン", "読点"]);
    add("、", &["|てん", "|テン", "|点", "|当店", "|東天", "|等点", "|読てん"]);
    add("\\n\\n", &["かいだんらく", "カイダンラク", "改段落", "あたらしいだんらく", "新しい段落", "次の段落"]);
    add("\\n", &["かいぎょう", "カイギョウ", "改行", "あたらしいぎょう", "新しい行", "次の行"]);
    add("？", &["ぎもんふ", "ギモンフ", "疑問符", "はてなまーく", "はてなマーク", "ハテナマーク", "クエスチョンマーク"]);
    add("！", &["かんたんふ", "カンタンフ", "感嘆符", "びっくりまーく", "びっくりマーク", "ビックリマーク", "エクスクラメーションマーク"]);
    add("・", &["なかぐろ", "ナカグロ", "中黒"]);
    add("…", &["さんてんりーだー", "三点リーダー", "三点リーダ"]);
    add("／", &["スラッシュ"]);
    add("＠", &["アットマーク"]);
    add("ー", &["ちょうおん", "長音"]);
    add("〜", &["なみせん", "波線"]);
    s
}
