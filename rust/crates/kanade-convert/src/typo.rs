//! フリック入力の打ち間違いの直し（Kotlin の `FlickTypos` と `KanaKanjiConverter.typoCorrections`）

use kanade_text::U16String;

use crate::{Candidate, KanaKanjiConverter};

/// 打ち間違いを1か所直すときに足すコスト（Mozc のコストで。名詞の語のコストの差がおよそ数千）
pub const TYPO_PENALTY: i64 = 2500;
/// 2か所の直しまで探す読みの長さ
pub const TYPO_TWO_MAX_LENGTH: usize = 6;
/// これより長い読みでは打ち間違いを探さない（読みの字ごとに変換し直すので）
pub const TYPO_MAX_LENGTH: usize = 12;

/// 同じキーの上で、濁点・半濁点・小書きを付け忘れる・付けすぎる字の組（azooKey の TypoCorrection のフリック用の表にならう）
const GROUPS: [&str; 29] = [
    "かが", "きぎ", "くぐ", "けげ", "こご", "さざ", "しじ", "すず", "せぜ", "そぞ", "ただ", "ちぢ", "つっづ", "てで", "とど", "はばぱ",
    "ひびぴ", "ふぶぷ", "へべぺ", "ほぼぽ", "あぁ", "いぃ", "うぅゔ", "えぇ", "おぉ", "やゃ", "ゆゅ", "よょ", "わゎ",
];

/// `c` を打つつもりで間違えやすい字（`c` 自身は含まない）。なければ空
pub fn alternatives(c: u16) -> Vec<u16> {
    for g in GROUPS {
        let g: Vec<u16> = g.encode_utf16().collect();
        if g.contains(&c) {
            return g.into_iter().filter(|&x| x != c).collect();
        }
    }
    Vec::new()
}

/// Java の `String.hashCode`
fn java_hash(s: &[u16]) -> i32 {
    s.iter().fold(0i32, |h, &c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// Java の `HashMap<String, _>`（既定の大きさ・消さない）を回したときの順で、`keys`（入れた順）を並べたときの位置。
/// 入れた順は同じ箱の中で保たれる（大きくするときの分け方も順を保つ）。1 つの箱に 8 個を超えて木になる場合は写していない
fn java_hashmap_order(keys: &[U16String]) -> Vec<usize> {
    let mut cap = 16usize;
    while keys.len() > cap * 3 / 4 {
        cap *= 2;
    }
    let bucket = |k: &U16String| {
        let h = java_hash(k);
        ((h ^ ((h as u32) >> 16) as i32) as u32 as usize) & (cap - 1)
    };
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by_key(|&i| bucket(&keys[i]));
    idx
}

impl KanaKanjiConverter {
    /// フリック入力の打ち間違い（濁点・半濁点・小書きの付け忘れや付けすぎ）を直した読みの変換のうち、
    /// 直した数×[`TYPO_PENALTY`] を足しても、打ったままの読みの変換よりコストが小さいもの（小さい順、`n` 件まで）。
    /// 直すのは1か所まで、読みが [`TYPO_TWO_MAX_LENGTH`] 文字以下なら2か所まで。返す候補のコストは、直したぶんを足したもの
    pub fn typo_corrections(&self, reading: &[u16], n: usize) -> Vec<Candidate> {
        if reading.len() < 2 || reading.len() > TYPO_MAX_LENGTH {
            return Vec::new();
        }
        let original = self.convert(reading, 1).first().map_or(i32::MAX, |c| c.cost) as i64;
        // 表記 → (直したぶんを足したコスト, 候補)。入れた順も持つ（Java の HashMap の並びを写すため）
        let mut keys: Vec<U16String> = Vec::new();
        let mut found: Vec<(i32, Candidate)> = Vec::new();
        let mut try_variant = |variant: &[u16], changes: i64| -> Option<i64> {
            let best = self.convert(variant, 1).into_iter().next()?;
            let score = best.cost as i64 + changes * TYPO_PENALTY;
            if score >= original {
                return None;
            }
            let text = best.text();
            match keys.iter().position(|k| *k == text) {
                None => {
                    keys.push(text);
                    found.push((score as i32, best));
                }
                Some(i) => {
                    if score < found[i].0 as i64 {
                        found[i] = (score as i32, best);
                    }
                }
            }
            Some(score)
        };
        let with = |s: &[u16], at: usize, c: u16| {
            let mut v = s.to_vec();
            v[at] = c;
            v
        };
        let mut best_one: Option<(U16String, i64)> = None;
        for i in 0..reading.len() {
            for a in alternatives(reading[i]) {
                let one = with(reading, i, a);
                if let Some(s) = try_variant(&one, 1) {
                    if best_one.as_ref().map_or(true, |b| s < b.1) {
                        best_one = Some((one.clone(), s));
                    }
                }
                if reading.len() > TYPO_TWO_MAX_LENGTH {
                    continue;
                }
                for (j, &c) in reading.iter().enumerate().skip(i + 1) {
                    for b in alternatives(c) {
                        try_variant(&with(&one, j, b), 2);
                    }
                }
            }
        }
        // 長い読みでは、一番よかった1か所の直しに、もう1か所だけ足してみる（全部の組を試すと遅いので）
        if reading.len() > TYPO_TWO_MAX_LENGTH {
            if let Some((one, _)) = best_one {
                for j in 0..one.len() {
                    if one[j] != reading[j] {
                        continue;
                    }
                    for b in alternatives(one[j]) {
                        try_variant(&with(&one, j, b), 2);
                    }
                }
            }
        }
        let mut order = java_hashmap_order(&keys);
        order.sort_by_key(|&i| found[i].0);
        order
            .into_iter()
            .take(n)
            .map(|i| {
                let (score, c) = &found[i];
                Candidate { words: c.words.clone(), cost: *score }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    #[test]
    fn alternatives_follow_the_flick_keys() {
        assert_eq!(alternatives(u16s("つ")[0]), u16s("っづ"));
        assert_eq!(alternatives(u16s("ぱ")[0]), u16s("はば"));
        assert!(alternatives(u16s("ん")[0]).is_empty());
    }

    #[test]
    fn java_hash_matches_string_hash_code() {
        // "ab".hashCode() == 3105、"あ".hashCode() == 12354
        assert_eq!(java_hash(&u16s("ab")), 3105);
        assert_eq!(java_hash(&u16s("あ")), 12354);
    }
}
