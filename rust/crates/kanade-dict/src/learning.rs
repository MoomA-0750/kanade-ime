//! 学習（Kotlin の `LearningHistory`）。読み→最後に選んだ表記。新しく選んだものほど残り、古いものから捨てる。
//! 保存の形（UTF-8 の行、古い順）: `読み<TAB>表記`

use crate::ordered::AccessOrderMap;
use crate::user::UserDictionary;
use kanade_text::U16String;
use std::sync::Mutex;

pub struct LearningHistory {
    map: Mutex<AccessOrderMap<U16String, U16String>>,
}

impl Default for LearningHistory {
    fn default() -> Self {
        LearningHistory::new(5000)
    }
}

impl LearningHistory {
    pub fn new(max_entries: usize) -> Self {
        LearningHistory {
            map: Mutex::new(AccessOrderMap::new(max_entries)),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, AccessOrderMap<U16String, U16String>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 変わったら true（保存の要否に使う）
    pub fn learn(&self, reading: &[u16], surface: &[u16]) -> bool {
        if reading.is_empty() || surface.is_empty() {
            return false;
        }
        let old = self.lock().put(reading.to_vec(), surface.to_vec());
        old.as_deref() != Some(surface)
    }

    /// 引く（引いた読みは新しい側へ動く。Kotlin の `LinkedHashMap.get` と同じ）
    pub fn lookup(&self, reading: &[u16]) -> Option<U16String> {
        self.lock().get(&reading.to_vec()).cloned()
    }

    pub fn clear(&self) {
        self.lock().clear();
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 保存の形（古い順）
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (r, s) in self.lock().iter() {
            out.push_str(&String::from_utf16_lossy(r));
            out.push('\t');
            out.push_str(&String::from_utf16_lossy(s).replace('\n', "\\n"));
            out.push('\n');
        }
        out
    }

    /// ラティスに入れるためのユーザー辞書の形。1 文字の読みは入れない
    pub fn as_dictionary(&self) -> UserDictionary {
        UserDictionary::new(
            self.lock()
                .iter()
                .filter(|(k, _)| k.len() >= 2)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    }

    pub fn parse(text: &str, max_entries: usize) -> LearningHistory {
        let h = LearningHistory::new(max_entries);
        {
            let mut m = h.lock();
            for line in crate::user::line_sequence(text) {
                if let Some(tab) = line.find('\t') {
                    if tab > 0 {
                        m.put(
                            kanade_text::u16s(&line[..tab]),
                            kanade_text::u16s(&line[tab + 1..].replace("\\n", "\n")),
                        );
                    }
                }
            }
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    #[test]
    fn learn_lookup_and_evict() {
        let h = LearningHistory::new(2);
        assert!(h.learn(&u16s("あ"), &u16s("亜")));
        assert!(!h.learn(&u16s("あ"), &u16s("亜")));
        h.learn(&u16s("い"), &u16s("井"));
        assert_eq!(h.lookup(&u16s("あ")), Some(u16s("亜"))); // あ が新しい側へ
        h.learn(&u16s("う"), &u16s("宇")); // い を捨てる
        assert_eq!(h.lookup(&u16s("い")), None);
        assert_eq!(h.write(), "あ\t亜\nう\t宇\n");
        let p = LearningHistory::parse("か\t下\\n2\n\nき\t木\n", 10);
        assert_eq!(p.lookup(&u16s("か")), Some(u16s("下\n2")));
        assert_eq!(p.len(), 2);
    }
}
