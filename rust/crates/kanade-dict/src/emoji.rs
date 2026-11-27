//! 絵文字の短い名前（Kotlin の `EmojiShortcodes`）。表は core のリソースの tsv を埋め込む（Kotlin と同じものを使う）

use crate::user::{is_kotlin_whitespace, line_sequence};
use kanade_text::{u16s, U16String};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

static DEFAULT_TSV: &str = include_str!(
    "../../../../core/src/main/resources/dev/mooma/kanade/core/dict/emoji-shortcodes.tsv"
);

#[derive(Clone, Debug)]
pub struct Entry {
    pub emoji: U16String,
    /// 短い名前（最初のものが代表）
    pub names: Vec<U16String>,
    /// タグと英語の説明の語
    pub words: Vec<U16String>,
}

/// 候補。`name` は候補の窓に出す名前（打った文字に合ったもの）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub emoji: U16String,
    pub name: U16String,
}

#[derive(Debug, Default)]
pub struct EmojiShortcodes {
    entries: Vec<Entry>,
    by_name: HashMap<U16String, usize>,
}

/// 名前に使う文字（`+1`・`t-rex`・`8ball` など）
pub fn is_name_char(c: u16) -> bool {
    matches!(c, 0x61..=0x7A | 0x30..=0x39)
        || c == b'_' as u16
        || c == b'+' as u16
        || c == b'-' as u16
}

impl EmojiShortcodes {
    pub fn new(entries: Vec<Entry>) -> Self {
        let mut by_name = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            for n in &e.names {
                by_name.entry(n.clone()).or_insert(i);
            }
        }
        EmojiShortcodes { entries, by_name }
    }

    pub fn empty() -> Self {
        Self::default()
    }

    /// 「絵文字<TAB>名前…<TAB>言葉…」の行から。`#` で始まる行と空の行は飛ばす
    pub fn parse(text: &str) -> Self {
        let mut entries = Vec::new();
        for line in line_sequence(text) {
            if line.chars().all(is_kotlin_whitespace) || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let names: Vec<U16String> = f
                .get(1)
                .map(|s| s.split(' ').filter(|x| !x.is_empty()).map(u16s).collect())
                .unwrap_or_default();
            if f[0].is_empty() || names.is_empty() {
                continue;
            }
            let words = f
                .get(2)
                .map(|s| s.split(' ').filter(|x| !x.is_empty()).map(u16s).collect())
                .unwrap_or_default();
            entries.push(Entry {
                emoji: u16s(f[0]),
                names,
                words,
            });
        }
        EmojiShortcodes::new(entries)
    }

    /// core に入れてある表
    pub fn default_table() -> Arc<EmojiShortcodes> {
        static TABLE: OnceLock<Arc<EmojiShortcodes>> = OnceLock::new();
        TABLE
            .get_or_init(|| Arc::new(EmojiShortcodes::parse(DEFAULT_TSV)))
            .clone()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 名前がちょうど `name` の絵文字
    pub fn exact(&self, name: &[u16]) -> Option<&[u16]> {
        self.by_name
            .get(name)
            .map(|&i| self.entries[i].emoji.as_slice())
    }

    /// `prefix` で始まる名前があるか
    pub fn has_name_starting_with(&self, prefix: &[u16]) -> bool {
        self.entries
            .iter()
            .any(|e| e.names.iter().any(|n| n.starts_with(prefix)))
    }

    /// `query` に合う絵文字を、よく合う順に（Kotlin の `search` と同じ組と順）
    pub fn search(&self, query: &[u16], recent: &[U16String], limit: usize) -> Vec<Match> {
        let q: U16String = query.iter().map(|&c| lower(c)).collect();
        if q.is_empty() {
            return Vec::new();
        }
        let (mut exact, mut head, mut inner, mut tagged) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let seps = [b'_' as u16, b'-' as u16];
        for e in &self.entries {
            let m = |name: &U16String| Match {
                emoji: e.emoji.clone(),
                name: name.clone(),
            };
            if let Some(n) = e.names.iter().find(|n| **n == q) {
                exact.push(m(n));
            } else if let Some(n) = e.names.iter().find(|n| n.starts_with(&q)) {
                head.push(m(n));
            } else if let Some(n) = e.names.iter().find(|n| {
                n.split(|c| seps.contains(c))
                    .skip(1)
                    .any(|w| w.starts_with(&q))
            }) {
                inner.push(m(n));
            } else if q.len() >= 2 && e.words.iter().any(|w| w.starts_with(&q)) {
                tagged.push(m(&e.names[0]));
            }
        }
        let rest: Vec<Match> = head.into_iter().chain(inner).chain(tagged).collect();
        let used: Vec<Match> = recent
            .iter()
            .filter_map(|r| rest.iter().find(|m| m.emoji == *r).cloned())
            .collect();
        let mut seen = std::collections::HashSet::new();
        exact
            .into_iter()
            .chain(used)
            .chain(rest)
            .filter(|m| seen.insert(m.emoji.clone()))
            .take(limit)
            .collect()
    }
}

/// Kotlin の `lowercase()`（名前は ASCII なので ASCII だけ下げる。ほかの文字は名前に合わない）
fn lower(c: u16) -> u16 {
    if (b'A' as u16..=b'Z' as u16).contains(&c) {
        c + 32
    } else {
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::lossy;

    #[test]
    fn default_table_search() {
        let t = EmojiShortcodes::default_table();
        assert!(t.len() > 1000);
        assert_eq!(t.exact(&u16s("rocket")).map(lossy), Some("🚀".into()));
        let m = t.search(&u16s("rocket"), &[], 45);
        assert_eq!(lossy(&m[0].emoji), "🚀");
        assert!(t.has_name_starting_with(&u16s("smi")));
        let sm = t.search(&u16s("sm"), &[], 45);
        let recent = vec![sm[3].emoji.clone()];
        let again = t.search(&u16s("sm"), &recent, 45);
        assert_eq!(again[0].emoji, sm[3].emoji);
    }
}
