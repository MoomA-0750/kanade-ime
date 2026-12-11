//! 辞書の N-best を言語モデルで並べ替える・Zenzai の方式で1位を確かめて直す（Kotlin の `core/convert/Reranker`）。
//! 並べ方は「モデルの対数確率 − β·ln(1+元の順位)」。並べ替えは安定で、比べ方は Java の `Float.compare`

use crate::{LanguageModel, LmError};
use kanade_text::U16String;
use std::cmp::Ordering;
use std::collections::HashSet;

/// Zenzai の方式で、1回の変換で確かめる回数の上限
pub const CORRECT_LIMIT: usize = 3;

/// `guard` で、直した文の辞書のコストが 1000 大きいごとに要る、モデルの対数確率の差
pub const DICTIONARY_WEIGHT: f32 = 0.5;

/// 読みと表記から辞書のコストを返す（分からなければ `None`）
pub type Cost<'a> = dyn FnMut(&[u16], &[u16]) -> Option<i32> + 'a;

/// 句読点の直後で区切る（Kotlin の `Reranker.CLAUSE_END`）
fn clauses(s: &[u16]) -> Vec<&[u16]> {
    const ENDS: &str = "、。，．！？!?,.";
    s.split_inclusive(|&c| ENDS.encode_utf16().any(|e| e == c)).collect()
}

/// 並べ替えの依頼（エンジンの `ImeCommand::RequestRerank` の中身）
#[derive(Debug, Clone, Default)]
pub struct RerankRequest {
    pub left_context: U16String,
    pub reading: U16String,
    pub candidates: Vec<U16String>,
    pub right_context: U16String,
    /// 文全体の依頼か（文節の依頼は false）
    pub sentence: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RerankResult {
    pub candidates: Vec<U16String>,
    pub generated: Option<U16String>,
}

/// 接頭辞で辞書を探し直す処理（その接頭辞で始まる経路が無ければ `None`）
pub type Constrained<'a> = dyn FnMut(&[u16]) -> Option<U16String> + 'a;

pub struct Reranker {
    pub top_k: usize,
    pub beta: f32,
}

impl Default for Reranker {
    fn default() -> Self {
        Reranker {
            top_k: 10,
            beta: 1.0,
        }
    }
}

/// `ln(1f + rank)`（Kotlin の `kotlin.math.ln(Float)` は double で計算して float にする）
pub fn ln_rank(rank: usize) -> f32 {
    ((1.0f32 + rank as f32) as f64).ln() as f32
}

/// Java の `Float.compare`（NaN は一番大きく、-0.0 < 0.0）
pub fn java_float_compare(a: f32, b: f32) -> Ordering {
    if a < b {
        return Ordering::Less;
    }
    if a > b {
        return Ordering::Greater;
    }
    // Float.floatToIntBits（NaN は 1 つの形にそろえる）の符号つきの比べ
    let bits = |x: f32| {
        if x.is_nan() {
            0x7fc0_0000i32
        } else {
            x.to_bits() as i32
        }
    };
    bits(a).cmp(&bits(b))
}

/// Kotlin の `indices.sortedByDescending { key }`（安定）
fn sorted_by_descending(keys: &[f32]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by(|&a, &b| java_float_compare(keys[b], keys[a]));
    idx
}

/// Kotlin の `distinct()`（先に出たものを残す）
pub fn distinct(items: impl IntoIterator<Item = U16String>) -> Vec<U16String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for x in items {
        if seen.insert(x.clone()) {
            out.push(x);
        }
    }
    out
}

impl Reranker {
    /// IME からの依頼をこなす。`correct_limit` が 0 より大きく、文全体の依頼で `constrained` があれば、Zenzai の方式で
    /// 辞書の1位を直し、それを先頭にして辞書の順のまま返す。そうでなければ上位を並べ替える
    pub fn rerank_request<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        request: &RerankRequest,
        correct_limit: usize,
        constrained: Option<&mut Constrained<'_>>,
        cost: Option<&mut Cost<'_>>,
    ) -> Result<Vec<U16String>, LmError> {
        if let (true, true, Some(c), Some(first)) = (
            correct_limit > 0,
            request.sentence,
            constrained,
            request.candidates.first(),
        ) {
            let mut top = self.correct(
                model,
                &request.left_context,
                &request.reading,
                first,
                correct_limit,
                &request.right_context,
                c,
            )?;
            if let Some(cost) = cost {
                top = self.guard(
                    model,
                    &request.left_context,
                    &request.reading,
                    first,
                    &top,
                    &request.right_context,
                    cost,
                )?;
            }
            return Ok(distinct(
                std::iter::once(top).chain(request.candidates.iter().cloned()),
            ));
        }
        Ok(self
            .rerank(
                model,
                &request.left_context,
                &request.reading,
                &request.candidates,
                false,
                &request.right_context,
            )?
            .candidates)
    }

    /// 直した文が辞書の1位を覆してよいかを、節ごとに見る（Kotlin の `Reranker.guard`）。直した節の辞書のコストが
    /// 大きいほど、モデルが元の節よりはっきり高く見積もっていることを求め、足りなければ元の節に戻す
    #[allow(clippy::too_many_arguments)]
    pub fn guard<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        left: &[u16],
        reading: &[u16],
        first: &[u16],
        corrected: &[u16],
        right: &[u16],
        cost: &mut Cost<'_>,
    ) -> Result<U16String, LmError> {
        if first == corrected {
            return Ok(corrected.to_vec());
        }
        let (mut readings, mut firsts, mut nexts) = (clauses(reading), clauses(first), clauses(corrected));
        if readings.len() != firsts.len() || readings.len() != nexts.len() {
            (readings, firsts, nexts) = (vec![reading], vec![first], vec![corrected]);
        }
        let mut out: U16String = Vec::new();
        for i in 0..readings.len() {
            let mut pick = nexts[i];
            if pick != firsts[i] {
                if let (Some(base), Some(next)) = (cost(readings[i], firsts[i]), cost(readings[i], pick)) {
                    if next > base {
                        let right: &[u16] = if i + 1 == readings.len() { right } else { &[] };
                        let context: U16String = left.iter().chain(out.iter()).copied().collect();
                        let pair = [firsts[i].to_vec(), pick.to_vec()];
                        let scores = model.score(&context, readings[i], &pair, right)?;
                        if scores[1] - scores[0] <= DICTIONARY_WEIGHT * (next - base) as f32 / 1000.0 {
                            pick = firsts[i];
                        }
                    }
                }
            }
            out.extend_from_slice(pick);
        }
        Ok(out)
    }

    /// Zenzai の方式で1位を直す（[`Reranker::drafts`] の最後）
    #[allow(clippy::too_many_arguments)]
    pub fn correct<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        left: &[u16],
        reading: &[u16],
        start: &[u16],
        limit: usize,
        right: &[u16],
        constrained: &mut Constrained<'_>,
    ) -> Result<U16String, LmError> {
        let mut tried = self.drafts(model, left, reading, start, limit, right, constrained)?;
        Ok(tried.pop().expect("drafts は start を含む"))
    }

    /// 確かめて直すで試した文（最初の `start` から、最後に出すものまで）。モデルが選んだ接頭辞で辞書を探し直し、
    /// 合格するか、`limit` 回確かめたら止める
    #[allow(clippy::too_many_arguments)]
    pub fn drafts<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        left: &[u16],
        reading: &[u16],
        start: &[u16],
        limit: usize,
        right: &[u16],
        constrained: &mut Constrained<'_>,
    ) -> Result<Vec<U16String>, LmError> {
        let mut tried = vec![start.to_vec()];
        for _ in 0..limit {
            let prefix = model.verify(left, reading, tried.last().unwrap(), right)?;
            if prefix.is_empty() {
                return Ok(tried);
            }
            let Some(next) = constrained(&prefix) else {
                return Ok(tried);
            };
            if tried.contains(&next) {
                return Ok(tried);
            }
            tried.push(next);
        }
        Ok(tried)
    }

    /// 予測の候補（読みと表記の組）を、左の文脈に続けて出てくる確率で並べ替える。モデルが対応しなければ `None`
    pub fn rank_predictions<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        left: &[u16],
        items: &[(U16String, U16String)],
    ) -> Result<Option<Vec<U16String>>, LmError> {
        if items.len() < 2 {
            return Ok(Some(items.iter().map(|(_, o)| o.clone()).collect()));
        }
        let Some(scores) = model.score_readings(left, items)? else {
            return Ok(None);
        };
        let keys: Vec<f32> = (0..items.len())
            .map(|i| scores[i] - self.beta * ln_rank(i))
            .collect();
        Ok(Some(distinct(
            sorted_by_descending(&keys)
                .into_iter()
                .map(|i| items[i].1.clone()),
        )))
    }

    /// 上位 `top_k` 件（と生成の結果）を採点して並べ替え、残りは元の順で後ろに付ける
    pub fn rerank<M: LanguageModel + ?Sized>(
        &self,
        model: &mut M,
        left: &[u16],
        reading: &[u16],
        candidates: &[U16String],
        use_generation: bool,
        right: &[u16],
    ) -> Result<RerankResult, LmError> {
        // 生成が空・途中切れなら、生成なしで続ける
        let generated = if use_generation {
            model.generate(left, reading, right)?
        } else {
            None
        };
        let head = distinct(
            candidates
                .iter()
                .take(self.top_k)
                .cloned()
                .chain(generated.iter().cloned()),
        );
        if head.is_empty() {
            return Ok(RerankResult {
                candidates: candidates.to_vec(),
                generated,
            });
        }
        let scores = model.score(left, reading, &head, right)?;
        let keys: Vec<f32> = head
            .iter()
            .enumerate()
            .map(|(i, h)| {
                // 辞書にない生成結果は、辞書の最下位と同じ扱いにする
                let rank = candidates.iter().position(|c| c == h).unwrap_or(self.top_k);
                scores[i] - self.beta * ln_rank(rank)
            })
            .collect();
        let ranked = sorted_by_descending(&keys)
            .into_iter()
            .map(|i| head[i].clone());
        Ok(RerankResult {
            candidates: distinct(ranked.chain(candidates.iter().cloned())),
            generated,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    /// Kotlin の `ln(1f + i)`（i = 0..10）を f32 のビットで出したもの（dictool lm-record の `ln` の行）
    const KOTLIN_LN_BITS: [u32; 11] = [
        0x00000000, 0x3f317218, 0x3f8c9f54, 0x3fb17218, 0x3fce0210, 0x3fe55860, 0x3ff91395,
        0x40051592, 0x400c9f54, 0x40135d8e, 0x4019771e,
    ];

    #[test]
    fn ln_rank_matches_kotlin_bits() {
        for (i, &bits) in KOTLIN_LN_BITS.iter().enumerate() {
            assert_eq!(ln_rank(i).to_bits(), bits, "ln(1+{i})");
        }
    }

    #[test]
    fn float_compare_is_java() {
        assert_eq!(
            java_float_compare(f32::NAN, f32::INFINITY),
            Ordering::Greater
        );
        assert_eq!(java_float_compare(-0.0, 0.0), Ordering::Less);
        assert_eq!(
            java_float_compare(f32::NEG_INFINITY, f32::NEG_INFINITY),
            Ordering::Equal
        );
        assert_eq!(java_float_compare(1.0, 2.0), Ordering::Less);
    }

    /// 決まった点を返すモデル
    struct Fixed {
        scores: Vec<f32>,
        verifies: Vec<U16String>,
        calls: usize,
    }

    impl LanguageModel for Fixed {
        fn score(
            &mut self,
            _: &[u16],
            _: &[u16],
            c: &[U16String],
            _: &[u16],
        ) -> Result<Vec<f32>, LmError> {
            Ok(self.scores[..c.len()].to_vec())
        }
        fn generate(
            &mut self,
            _: &[u16],
            _: &[u16],
            _: &[u16],
        ) -> Result<Option<U16String>, LmError> {
            Ok(Some(u16s("生成")))
        }
        fn verify(
            &mut self,
            _: &[u16],
            _: &[u16],
            _: &[u16],
            _: &[u16],
        ) -> Result<U16String, LmError> {
            self.calls += 1;
            Ok(self
                .verifies
                .get(self.calls - 1)
                .cloned()
                .unwrap_or_default())
        }
    }

    fn strs(v: &[U16String]) -> Vec<String> {
        v.iter().map(|s| String::from_utf16_lossy(s)).collect()
    }

    #[test]
    fn rerank_keeps_ties_stable_and_appends_rest() {
        let mut m = Fixed {
            scores: vec![0.0, 0.0, 5.0],
            verifies: vec![],
            calls: 0,
        };
        let r = Reranker {
            top_k: 3,
            beta: 1.0,
        };
        let cands: Vec<U16String> = ["a", "b", "c", "d"].iter().map(|s| u16s(s)).collect();
        let res = r.rerank(&mut m, &[], &[], &cands, false, &[]).unwrap();
        assert_eq!(strs(&res.candidates), ["c", "a", "b", "d"]);
        // 生成した文は辞書の最下位（top_k）の扱い
        let mut m = Fixed {
            scores: vec![0.0, 0.0, 0.0, 10.0],
            verifies: vec![],
            calls: 0,
        };
        let res = r.rerank(&mut m, &[], &[], &cands, true, &[]).unwrap();
        assert_eq!(strs(&res.candidates), ["生成", "a", "b", "c", "d"]);
    }

    #[test]
    fn guard_keeps_the_dictionary_unless_the_model_is_sure_enough() {
        let r = Reranker::default();
        // 辞書のコストの差 2000 には、対数確率で 1.0 を超える差が要る
        let mut cost = |_: &[u16], t: &[u16]| Some(if lossy(t).starts_with('広') { 1000 } else { 3000 });
        let mut run = |scores: Vec<f32>, reading: &str, first: &str, corrected: &str| {
            let mut m = Fixed { scores, verifies: vec![], calls: 0 };
            let v = r
                .guard(&mut m, &[], &u16s(reading), &u16s(first), &u16s(corrected), &[], &mut cost)
                .unwrap();
            lossy(&v)
        };
        assert_eq!(run(vec![-1.0, -0.5], "ひろい", "広い", "拾い"), "広い");
        assert_eq!(run(vec![-2.0, -0.5], "ひろい", "広い", "拾い"), "拾い");
        // 節ごとに見る（足りない節だけ元に戻し、コストが大きくない節は直したまま）
        assert_eq!(run(vec![-1.0, -0.5], "ひろい、ひろい", "広い、拾う", "拾い、広う"), "広い、広う");
    }

    fn lossy(s: &[u16]) -> String {
        String::from_utf16_lossy(s)
    }

    #[test]
    fn correct_follows_constrained_until_pass_or_repeat() {
        let r = Reranker::default();
        let mut m = Fixed {
            scores: vec![],
            verifies: vec![u16s("X"), u16s("Y"), u16s("X")],
            calls: 0,
        };
        let mut c = |p: &[u16]| Some([p, &u16s("続き")[..]].concat());
        let tried = r
            .drafts(&mut m, &[], &[], &u16s("start"), 5, &[], &mut c)
            .unwrap();
        assert_eq!(strs(&tried), ["start", "X続き", "Y続き"]);
        let mut m = Fixed {
            scores: vec![],
            verifies: vec![u16s("X")],
            calls: 0,
        };
        let mut none = |_: &[u16]| None;
        let req = RerankRequest {
            candidates: vec![u16s("s"), u16s("t")],
            sentence: true,
            ..Default::default()
        };
        assert_eq!(
            strs(&r.rerank_request(&mut m, &req, 3, Some(&mut none), None).unwrap()),
            ["s", "t"]
        );
    }
}
