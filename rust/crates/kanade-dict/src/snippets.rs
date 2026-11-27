//! スニペット（Kotlin の `Snippets`）。打った文字の並びの末尾がキーと一致した瞬間に、出力へ置き換える

use crate::user::parse_pairs;
use kanade_text::U16String;

#[derive(Clone, Debug, Default)]
pub struct Snippets {
    /// 長いキーから先に（同じ長さは書いた順）。同じキーは最初のものだけ
    sorted: Vec<(U16String, U16String)>,
}

impl Snippets {
    pub fn new(entries: Vec<(U16String, U16String)>) -> Self {
        let mut seen = std::collections::HashSet::new();
        let mut sorted: Vec<(U16String, U16String)> = entries
            .into_iter()
            .filter(|(k, _)| seen.insert(k.clone()))
            .collect();
        sorted.sort_by_key(|e| std::cmp::Reverse(e.0.len())); // 安定（Kotlin の sortedByDescending）
        Snippets { sorted }
    }

    pub fn parse(text: &str) -> Self {
        Snippets::new(parse_pairs(text))
    }

    pub fn len(&self) -> usize {
        self.sorted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sorted.is_empty()
    }

    /// `typed` の末尾に一致するキーと出力
    pub fn match_suffix(&self, typed: &[u16]) -> Option<(&[u16], &[u16])> {
        self.sorted
            .iter()
            .find(|(k, _)| typed.ends_with(k))
            .map(|(k, v)| (k.as_slice(), v.as_slice()))
    }

    pub fn max_key_length(&self) -> usize {
        self.sorted.first().map_or(0, |(k, _)| k.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::{lossy, u16s};

    #[test]
    fn longest_key_first() {
        let s = Snippets::parse("-> →\n--> ⟶\n-> 二つ目\n");
        assert_eq!(s.len(), 2);
        let (k, v) = s.match_suffix(&u16s("a-->")).unwrap();
        assert_eq!((lossy(k), lossy(v)), ("-->".into(), "⟶".into()));
        let (k, v) = s.match_suffix(&u16s("a->")).unwrap();
        assert_eq!((lossy(k), lossy(v)), ("->".into(), "→".into()));
        assert!(s.match_suffix(&u16s(">")).is_none());
    }
}
