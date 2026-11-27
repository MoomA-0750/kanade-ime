//! 共通試験の偽の辞書（docs/GOLDEN.md の `dict: fake`）。Kotlin の `Golden.FakeSource` と同じ決まり

use crate::types::{CandidateSource, Conversion, Segment};
use kanade_dict::LearningHistory;
use kanade_text::{u16s, U16String};

#[derive(Default)]
pub struct FakeSource {
    learned: LearningHistory,
    predict: bool,
}

impl FakeSource {
    pub fn new(predict: bool) -> Self {
        FakeSource {
            learned: LearningHistory::default(),
            predict,
        }
    }
}

fn wrap(open: &str, r: &[u16], close: &str) -> U16String {
    let mut s = u16s(open);
    s.extend_from_slice(r);
    s.extend(u16s(close));
    s
}

impl CandidateSource for FakeSource {
    /// 1 つ目は読みを 2 文字ずつの文節 `{..}`、2 つ目は全体を 1 文節 `<..>`
    fn convert(&self, reading: &[u16], _n: i32) -> Vec<Conversion> {
        vec![
            Conversion::new(
                reading
                    .chunks(2)
                    .map(|c| Segment {
                        reading: c.to_vec(),
                        surface: wrap("{", c, "}"),
                    })
                    .collect(),
            ),
            Conversion::new(vec![Segment {
                reading: reading.to_vec(),
                surface: wrap("<", reading, ">"),
            }]),
        ]
    }

    fn segment_candidates(&self, reading: &[u16], _n: i32) -> Vec<U16String> {
        vec![
            wrap("{", reading, "}"),
            wrap("<", reading, ">"),
            reading.to_vec(),
        ]
    }

    fn pinned(&self, reading: &[u16]) -> Vec<U16String> {
        self.learned.lookup(reading).into_iter().collect()
    }

    fn learn(&self, reading: &[u16], surface: &[u16]) {
        self.learned.learn(reading, surface);
    }

    fn label_for(&self, reading: &[u16], candidate: &[u16]) -> Option<U16String> {
        (candidate == reading).then(|| u16s("ひらがな"))
    }

    fn predict_with_readings(&self, reading: &[u16], n: i32) -> Vec<(U16String, U16String)> {
        if !self.predict || reading.ends_with(&u16s("ん")) {
            return Vec::new();
        }
        let mut list: Vec<(U16String, U16String)> = ["か", "さ", "た"]
            .iter()
            .map(|k| {
                let mut r = reading.to_vec();
                r.extend(u16s(k));
                let s = wrap("《", &r, "》");
                (r, s)
            })
            .collect();
        list.push((reading.to_vec(), reading.to_vec()));
        if reading.ends_with(&u16s("う")) {
            for item in &mut list {
                item.0.clear();
            }
        }
        list.truncate(n.max(0) as usize);
        list
    }
}
