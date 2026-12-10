//! 確定済みの文字の再変換と、その読み（Kotlin の `InputEngine.reconvert`・`reconvertByDictionary`・`piecesOf`・
//! `readingOf`・`canReconvert`）

use kanade_text::{width, KanaUnit, U16String};

use crate::convert::new_seg;
use crate::engine::{distinct, raw_of, Conv, Engine, Phase, Seg, Source, MAX_CONTEXT};
use crate::types::{ImeCommand, Segment};

/// 再変換で読みを決めた区切り。`known` は確定したときに覚えた文節（でなければ、かななどをそのまま読みにしたもの）
struct Piece {
    surface: U16String,
    reading: U16String,
    known: bool,
}

/// 分け方の途中（始まり, 終わり, 覚えた文節か, 読み）の並び
type Split = Vec<(usize, usize, bool, U16String)>;

/// かなか漢字（Unicode の Hiragana・Katakana・Han の字。長音「ー」は含まない）を含むか。
/// Space・Ctrl+Shift+R で再変換を始める選択の条件（Kotlin の `hasJapaneseText`）
pub fn has_japanese_text(text: &[u16]) -> bool {
    char::decode_utf16(text.iter().copied()).filter_map(Result::ok).any(|c| {
        matches!(u32::from(c),
            // Hiragana
            0x3041..=0x3096 | 0x309D..=0x309F | 0x1B001..=0x1B11F | 0x1B132 | 0x1B150..=0x1B152 | 0x1F200
            // Katakana
            | 0x30A1..=0x30FA | 0x30FD..=0x30FF | 0x31F0..=0x31FF | 0x32D0..=0x32FE | 0x3300..=0x3357
            | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D | 0x1AFF0..=0x1AFFE | 0x1B000 | 0x1B120..=0x1B122 | 0x1B155 | 0x1B164..=0x1B167
            // Han
            | 0x2E80..=0x2E99 | 0x2E9B..=0x2EF3 | 0x2F00..=0x2FD5 | 0x3005 | 0x3007 | 0x3021..=0x3029 | 0x3038..=0x303B
            | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFA6D | 0xFA70..=0xFAD9 | 0x16FE2..=0x16FE3 | 0x16FF0..=0x16FF1
            | 0x20000..=0x2A6DF | 0x2A700..=0x2EE5D | 0x2F800..=0x2FA1D | 0x30000..=0x323AF)
    })
}

/// Kotlin の `Char.isISOControl`
fn is_iso_control(c: u16) -> bool {
    c <= 0x1F || (0x7F..=0x9F).contains(&c)
}

fn fits_reconversion(selected: &[u16]) -> bool {
    !selected.is_empty() && selected.len() <= MAX_CONTEXT && !selected.iter().any(|&c| is_iso_control(c))
}

impl Engine {
    /// 確定済みの文字（アプリで選んだもの）を変換し直す。読みが分からなければ None（何もしない）。
    /// アプリ側は、選んでいる範囲を未確定文字列が置き換える
    pub fn reconvert(&mut self, selected: &[u16]) -> Option<Vec<ImeCommand>> {
        if !self.s.japanese || self.is_composing() || !fits_reconversion(selected) {
            return None;
        }
        let source = self.source.clone()?;
        let Some(pieces) = self.pieces_of(selected) else {
            return self.reconvert_by_dictionary(selected, &source);
        };
        let r: U16String = pieces.iter().flat_map(|p| p.reading.iter().copied()).collect();
        self.set_reading_units(&r);
        if pieces.iter().all(|p| !p.known) {
            // かなだけ: ふつうに変換を始める
            return self.start_reconversion(selected);
        }
        // 確定したときの文節の区切りと表記のまま始める（元の表記が各文節の最初の候補。Space で次へ）
        let count = self.s.settings.candidate_count;
        let mut segs = Vec::new();
        for p in &pieces {
            if p.known {
                segs.push(known_seg(&p.reading, &p.surface, source.as_ref(), count));
            } else {
                let conv = source.convert(&p.reading, 1).into_iter().next().unwrap_or_else(|| {
                    crate::types::Conversion::new(vec![Segment { reading: p.reading.clone(), surface: p.surface.clone() }])
                });
                for s in &conv.segments {
                    segs.push(new_seg(&s.reading, &s.surface, source.as_ref(), count));
                }
            }
        }
        Some(self.enter_reconversion(segs, selected))
    }

    /// 確定したときに覚えていない文（ほかのキーボードや音声で入れた文）の再変換。逆引きの辞書で読みを求め、
    /// 元の表記で始まる経路を辞書で探して、元の文節の区切りと表記のまま変換中にする（見つからなければ、ふつうに変換を始める）
    fn reconvert_by_dictionary(&mut self, selected: &[u16], source: &Source) -> Option<Vec<ImeCommand>> {
        let r = source.reverse_reading(selected).filter(|r| !r.is_empty())?;
        self.set_reading_units(&r);
        let Some(conv) = source.convert_with_prefix(&r, selected).filter(|c| c.text() == selected) else {
            return self.start_reconversion(selected);
        };
        let count = self.s.settings.candidate_count;
        let segs = conv
            .segments
            .iter()
            .map(|s| known_seg(&s.reading, &s.surface, source.as_ref(), count))
            .collect();
        Some(self.enter_reconversion(segs, selected))
    }

    /// `selected` を再変換できるか（長さが [`MAX_CONTEXT`] まで・1行で、読みが分かる）。日本語オン・入力中かは見ない
    pub fn can_reconvert(&self, selected: &[u16]) -> bool {
        self.source.is_some() && fits_reconversion(selected) && self.reading_of(selected).is_some()
    }

    /// `text` の読み。確定したときに覚えた表記（文節か文全体）をつないで作る。かな・記号などはそのまま読みにする。
    /// 漢字などで覚えていない文字があれば、逆引きの辞書で求める（それでも読めなければ None）
    pub fn reading_of(&self, text: &[u16]) -> Option<U16String> {
        match self.pieces_of(text) {
            Some(p) => Some(p.iter().flat_map(|p| p.reading.iter().copied()).collect()),
            None => self.source.as_ref()?.reverse_reading(text),
        }
    }

    /// 読みを 1 字ずつの単位にして、カーソルを末尾に置く
    fn set_reading_units(&mut self, r: &[u16]) {
        self.c.units = r.iter().map(|&c| KanaUnit::new(vec![c], raw_of(&[c]))).collect();
        self.c.caret = self.c.units.len();
    }

    /// ふつうに変換を始める（始められなければ元に戻して None）
    fn start_reconversion(&mut self, selected: &[u16]) -> Option<Vec<ImeCommand>> {
        let mut cmds = self.start_conversion();
        if !self.is_converting() {
            self.reset_inner();
            return None;
        }
        self.c.reconvert_original = Some(selected.to_vec());
        cmds.extend(self.conversion_view());
        Some(cmds)
    }

    fn enter_reconversion(&mut self, segs: Vec<Seg>, selected: &[u16]) -> Vec<ImeCommand> {
        self.phase = Phase::Converting(Conv { segs, focus: 0, seg_rerank: None });
        self.c.show_reading = false;
        self.c.reconvert_original = Some(selected.to_vec());
        self.conversion_view()
    }

    /// `text` を、確定したときに覚えた文節と、かな・記号など字から読めるものに分ける（区切りの少ない分け方）。
    /// 分けられなければ、文全体として覚えたものを使う。漢字などで覚えていない文字があれば None
    fn pieces_of(&self, text: &[u16]) -> Option<Vec<Piece>> {
        let n = text.len();
        // 各位置までの一番よい分け方（Kotlin と同じく、同じ数なら先に見つけたもの）
        let mut best: Vec<Option<Split>> = vec![None; n + 1];
        best[0] = Some(Vec::new());
        let offer = |best: &mut Vec<Option<Split>>, end: usize, list: Split| {
            if best[end].as_ref().map_or(true, |cur| cur.len() > list.len()) {
                best[end] = Some(list);
            }
        };
        for i in 0..n {
            let Some(so) = best[i].clone() else { continue };
            let c = text[i];
            if !width::is_ideographic(c) {
                let r = width::to_hiragana(&[c]);
                let mut list = so.clone();
                match list.last_mut() {
                    Some(last) if !last.2 => {
                        last.1 = i + 1;
                        last.3.extend(r);
                    }
                    _ => list.push((i, i + 1, false, r)),
                }
                offer(&mut best, i + 1, list);
            }
            for (surface, r) in &self.s.segment_readings {
                if surface.is_empty() || !text[i..].starts_with(surface) {
                    continue;
                }
                let mut list = so.clone();
                list.push((i, i + surface.len(), true, r.clone()));
                offer(&mut best, i + surface.len(), list);
            }
        }
        let to_pieces = |v: Split| {
            v.into_iter()
                .map(|(a, b, known, reading)| Piece { surface: text[a..b].to_vec(), reading, known })
                .collect()
        };
        if let Some(v) = best[n].take() {
            return Some(to_pieces(v));
        }
        self.s
            .committed_readings
            .get(text)
            .map(|r| vec![Piece { surface: text.to_vec(), reading: r.clone(), known: true }])
    }
}

/// 元の表記を最初の候補にした文節（並べ替えは済んだものとする）
fn known_seg(reading: &[u16], surface: &[u16], source: &dyn crate::types::CandidateSource, count: i32) -> Seg {
    let pinned = source.pinned(reading);
    let candidates = distinct(
        std::iter::once(surface.to_vec())
            .chain(pinned.iter().cloned())
            .chain(source.segment_candidates(reading, count)),
    );
    let mut seg = Seg::new(reading.to_vec(), candidates, pinned);
    seg.reranked = true;
    seg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_text_is_kana_or_han() {
        for t in ["仮名", "あ", "ア", "ｱ", "abc漢", "𠮟"] {
            assert!(has_japanese_text(&kanade_text::u16s(t)), "{t}");
        }
        for t in ["", "abc", "ー", "。", "、 123", "ａｂｃ", "😀"] {
            assert!(!has_japanese_text(&kanade_text::u16s(t)), "{t}");
        }
    }
}
