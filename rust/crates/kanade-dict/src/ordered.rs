//! Java の `LinkedHashMap`（`accessOrder=true`、上限つき）の写し。引くと新しい側へ動き、上限を超えたら一番古いものを捨てる。
//! 学習（5000 件）と、エンジンの並べ替えの覚え（64 件）で使う。

use indexmap::IndexMap;
use std::hash::Hash;

#[derive(Clone, Debug)]
pub struct AccessOrderMap<K: Hash + Eq, V> {
    map: IndexMap<K, V>,
    max: usize,
}

impl<K: Hash + Eq, V> AccessOrderMap<K, V> {
    pub fn new(max: usize) -> Self {
        AccessOrderMap {
            map: IndexMap::new(),
            max,
        }
    }

    /// 引く（あれば新しい側へ動かす。Java の `get`）
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let i = self.map.get_index_of(key)?;
        let last = self.map.len() - 1;
        self.map.move_index(i, last);
        self.map.get_index(last).map(|(_, v)| v)
    }

    /// 入れる（Java の `put`）。あった鍵は値を替えて新しい側へ動かし（捨てない）、無かった鍵は足してから上限を超えた分の古いものを捨てる。前の値を返す
    pub fn put(&mut self, key: K, value: V) -> Option<V> {
        if let Some(i) = self.map.get_index_of(&key) {
            let last = self.map.len() - 1;
            self.map.move_index(i, last);
            return Some(std::mem::replace(&mut self.map[last], value));
        }
        self.map.insert(key, value);
        if self.map.len() > self.max {
            self.map.shift_remove_index(0);
        }
        None
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 古い順に
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.map.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_moves_to_newest_and_evicts_eldest() {
        let mut m = AccessOrderMap::new(3);
        m.put(1, "a");
        m.put(2, "b");
        m.put(3, "c");
        assert_eq!(m.get(&1), Some(&"a")); // 1 が新しい側へ
        m.put(4, "d"); // 2 を捨てる
        assert_eq!(m.iter().map(|(k, _)| *k).collect::<Vec<_>>(), vec![3, 1, 4]);
        assert_eq!(m.put(3, "C"), Some("c")); // あった鍵は捨てずに動かす
        assert_eq!(m.iter().map(|(k, _)| *k).collect::<Vec<_>>(), vec![1, 4, 3]);
        assert_eq!(m.get(&2), None);
    }
}
