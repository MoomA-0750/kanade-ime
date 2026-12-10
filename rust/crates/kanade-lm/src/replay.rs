//! 段②の再生（docs/RUST-PHASE2-DESIGN.md 4 章・8 章 8）。Kotlin の `dictool lm-record` が書いた
//! ネイティブとの境の記録（testdata/lm/*.tsv。形は dictool の LmRecord.kt）を読み、文×方式ごとの列を**順に**返す。
//! i 番目の呼び出しの入力（種類・プロンプト・候補のバイト列・最大のトークン数）が記録と違えば失敗にする
//! （KV の使い回しで答えが呼ぶ順に依存しうるので、入力で引かない）

use crate::{LmError, NativeLm};
use kanade_text::{unesc, U16String};

/// 再生の食い違い（[`LmError::Failed`] の値）
pub const MISMATCH: i32 = -100;

#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Score {
        prompt: Vec<u8>,
        candidates: Vec<Vec<u8>>,
        out: Option<Vec<f32>>,
    },
    Verify {
        prompt: Vec<u8>,
        candidate: Vec<u8>,
        out: Option<Vec<u8>>,
    },
    Greedy {
        prompt: Vec<u8>,
        max_tokens: i32,
        out: Option<Vec<u8>>,
    },
}

/// 文×方式の1つの列
#[derive(Debug, Clone)]
pub struct Sequence {
    /// 評価セットの文の番号（特別な列は -1）
    pub case: i64,
    pub mode: String,
    pub reading: U16String,
    pub left: U16String,
    pub right: U16String,
    pub calls: Vec<Call>,
    /// Kotlin でのその方式の1位
    pub top: Option<U16String>,
}

/// 記録の1ファイル
#[derive(Debug, Clone)]
pub struct Record {
    pub name: String,
    /// `zenzai` か `context`
    pub kind: String,
    /// Kotlin の `ln(1f + i)`（i = 0..10）の f32 のビット
    pub ln_bits: Vec<u32>,
    /// 辞書・gguf・llama.cpp の版（`meta` 行。キーと値の並び）
    pub meta: Vec<(String, String)>,
    pub sequences: Vec<Sequence>,
}

fn hex(s: &str) -> Result<Option<Vec<u8>>, String> {
    if s == "!" {
        return Ok(None);
    }
    if !s.len().is_multiple_of(2) {
        return Err(format!("16進の長さが奇数: {s}"));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("16進でない: {e}")))
        .collect::<Result<Vec<u8>, String>>()
        .map(Some)
}

fn need(s: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    s.ok_or_else(|| "入力に ! がある".to_string())
}

fn text(s: &str) -> Result<U16String, String> {
    unesc(s).ok_or_else(|| format!("文字列の書き方が違う: {s}"))
}

fn floats(s: &str) -> Result<Option<Vec<f32>>, String> {
    if s == "!" {
        return Ok(None);
    }
    if s.is_empty() {
        return Ok(Some(Vec::new()));
    }
    s.split(',')
        .map(|b| {
            u32::from_str_radix(b, 16)
                .map(f32::from_bits)
                .map_err(|e| format!("f32 のビットでない: {b}: {e}"))
        })
        .collect::<Result<Vec<f32>, String>>()
        .map(Some)
}

fn last_seq(seqs: &mut [Sequence], n: usize) -> Result<&mut Sequence, String> {
    seqs.last_mut()
        .ok_or_else(|| format!("{} 行目: case より前に呼び出しがある", n + 2))
}

impl Record {
    /// 記録を読む
    pub fn parse(src: &str) -> Result<Record, String> {
        let mut lines = src.lines();
        let head: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        if head.first() != Some(&"#lm-record") || head.get(1) != Some(&"v1") || head.len() < 4 {
            return Err(format!("lm-record v1 の頭でない: {:?}", head));
        }
        let mut rec = Record {
            name: head[2].into(),
            kind: head[3].into(),
            ln_bits: Vec::new(),
            meta: Vec::new(),
            sequences: Vec::new(),
        };
        for (n, line) in lines.enumerate() {
            let f: Vec<&str> = line.split('\t').collect();
            let err = |e: String| format!("{} 行目: {e}", n + 2);
            match f[0] {
                "ln" => {
                    rec.ln_bits = f[1]
                        .split(',')
                        .map(|b| u32::from_str_radix(b, 16).map_err(|e| err(e.to_string())))
                        .collect::<Result<_, _>>()?
                }
                "meta" if f.len() == 3 => rec.meta.push((f[1].into(), f[2].into())),
                "case" if f.len() == 6 => rec.sequences.push(Sequence {
                    case: f[1].parse().map_err(|e| err(format!("{e}")))?,
                    mode: f[2].into(),
                    reading: text(f[3]).map_err(err)?,
                    left: text(f[4]).map_err(err)?,
                    right: text(f[5]).map_err(err)?,
                    calls: Vec::new(),
                    top: None,
                }),
                "score" if f.len() == 4 => {
                    let (count, list) = f[2]
                        .split_once(':')
                        .ok_or_else(|| err("候補の数が無い".into()))?;
                    let count: usize = count.parse().map_err(|e| err(format!("{e}")))?;
                    let candidates: Vec<Vec<u8>> = if count == 0 {
                        Vec::new()
                    } else {
                        list.split(',')
                            .map(|c| hex(c).and_then(need))
                            .collect::<Result<_, _>>()
                            .map_err(err)?
                    };
                    if candidates.len() != count {
                        return Err(err(format!("候補の数が {count} でない")));
                    }
                    let call = Call::Score {
                        prompt: hex(f[1]).and_then(need).map_err(err)?,
                        candidates,
                        out: floats(f[3]).map_err(err)?,
                    };
                    last_seq(&mut rec.sequences, n)?.calls.push(call);
                }
                "verify" if f.len() == 4 => {
                    let call = Call::Verify {
                        prompt: hex(f[1]).and_then(need).map_err(err)?,
                        candidate: hex(f[2]).and_then(need).map_err(err)?,
                        out: hex(f[3]).map_err(err)?,
                    };
                    last_seq(&mut rec.sequences, n)?.calls.push(call);
                }
                "greedy" if f.len() == 4 => {
                    let call = Call::Greedy {
                        prompt: hex(f[1]).and_then(need).map_err(err)?,
                        max_tokens: f[2].parse().map_err(|e| err(format!("{e}")))?,
                        out: hex(f[3]).map_err(err)?,
                    };
                    last_seq(&mut rec.sequences, n)?.calls.push(call);
                }
                "top" if f.len() == 2 => {
                    last_seq(&mut rec.sequences, n)?.top = if f[1] == "!" {
                        None
                    } else {
                        Some(text(f[1]).map_err(err)?)
                    }
                }
                "" => {}
                _ => return Err(err(format!("知らない行: {}", f[0]))),
            }
        }
        Ok(rec)
    }
}

/// 記録した1つの列を順に返す [`NativeLm`]
pub struct ReplayModel {
    calls: Vec<Call>,
    pos: usize,
    mismatch: Option<String>,
}

fn short(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(60).collect::<String>())
    } else {
        s.into_owned()
    }
}

impl ReplayModel {
    pub fn new(calls: Vec<Call>) -> ReplayModel {
        ReplayModel {
            calls,
            pos: 0,
            mismatch: None,
        }
    }

    /// 列を全部使ったか・食い違いが無かったか
    pub fn finish(&self) -> Result<(), String> {
        if let Some(m) = &self.mismatch {
            return Err(m.clone());
        }
        if self.pos != self.calls.len() {
            return Err(format!(
                "記録の呼び出し {} 件のうち {} 件しか呼ばれなかった",
                self.calls.len(),
                self.pos
            ));
        }
        Ok(())
    }

    fn next(&mut self, got: &Call) -> Result<Call, LmError> {
        if self.mismatch.is_some() {
            return Err(LmError::Failed(MISMATCH));
        }
        let i = self.pos;
        let Some(want) = self.calls.get(i).cloned() else {
            self.mismatch = Some(format!(
                "{} 番目の呼び出しが記録に無い: {}",
                i + 1,
                describe(got)
            ));
            return Err(LmError::Failed(MISMATCH));
        };
        let same = match (&want, got) {
            (
                Call::Score {
                    prompt: a,
                    candidates: b,
                    ..
                },
                Call::Score {
                    prompt: c,
                    candidates: d,
                    ..
                },
            ) => a == c && b == d,
            (
                Call::Verify {
                    prompt: a,
                    candidate: b,
                    ..
                },
                Call::Verify {
                    prompt: c,
                    candidate: d,
                    ..
                },
            ) => a == c && b == d,
            (
                Call::Greedy {
                    prompt: a,
                    max_tokens: b,
                    ..
                },
                Call::Greedy {
                    prompt: c,
                    max_tokens: d,
                    ..
                },
            ) => a == c && b == d,
            _ => false,
        };
        if !same {
            self.mismatch = Some(format!(
                "{} 番目の呼び出しの入力が違う: 記録 {} / Rust {}",
                i + 1,
                describe(&want),
                describe(got)
            ));
            return Err(LmError::Failed(MISMATCH));
        }
        self.pos += 1;
        Ok(want)
    }
}

fn describe(c: &Call) -> String {
    match c {
        Call::Score {
            prompt, candidates, ..
        } => {
            let cs: Vec<String> = candidates.iter().map(|c| short(c)).collect();
            format!("score({} | {})", short(prompt), cs.join(" / "))
        }
        Call::Verify {
            prompt, candidate, ..
        } => format!("verify({} | {})", short(prompt), short(candidate)),
        Call::Greedy {
            prompt, max_tokens, ..
        } => format!("greedy({} | {max_tokens})", short(prompt)),
    }
}

fn answer<T>(out: Option<T>) -> Result<T, LmError> {
    // 記録で null（中断・失敗）だったもの。評価では起きないはず
    out.ok_or(LmError::Failed(-1))
}

impl NativeLm for ReplayModel {
    fn score(&mut self, prompt: &[u8], candidates: &[Vec<u8>]) -> Result<Vec<f32>, LmError> {
        match self.next(&Call::Score {
            prompt: prompt.to_vec(),
            candidates: candidates.to_vec(),
            out: None,
        })? {
            Call::Score { out, .. } => answer(out),
            _ => unreachable!(),
        }
    }

    fn verify(&mut self, prompt: &[u8], candidate: &[u8]) -> Result<Vec<u8>, LmError> {
        match self.next(&Call::Verify {
            prompt: prompt.to_vec(),
            candidate: candidate.to_vec(),
            out: None,
        })? {
            Call::Verify { out, .. } => answer(out),
            _ => unreachable!(),
        }
    }

    fn greedy(&mut self, prompt: &[u8], max_tokens: i32) -> Result<Vec<u8>, LmError> {
        match self.next(&Call::Greedy {
            prompt: prompt.to_vec(),
            max_tokens,
            out: None,
        })? {
            Call::Greedy { out, .. } => answer(out),
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "#lm-record\tv1\tt\tzenzai\nln\t00000000,3f317218\ncase\t0\trerank10\tあ\t\t\nscore\te38182\t2:e4ba9c,\t3f800000,ff800000\nverify\t61\t62\t0063\ngreedy\t61\t9\t\ntop\t亜\ncase\t-1\tx\t\\u000A\t\t\ntop\t!\n";

    #[test]
    fn parse_and_replay_in_order() {
        let r = Record::parse(SAMPLE).unwrap();
        assert_eq!(r.ln_bits, [0, 0x3f317218]);
        assert_eq!(r.sequences.len(), 2);
        let s = &r.sequences[0];
        assert_eq!(s.top.as_deref(), Some(&kanade_text::u16s("亜")[..]));
        assert!(r.sequences[1].top.is_none());
        assert_eq!(r.sequences[1].reading, vec![0x0A]);
        let mut m = ReplayModel::new(s.calls.clone());
        let out = m
            .score("あ".as_bytes(), &["亜".as_bytes().to_vec(), Vec::new()])
            .unwrap();
        assert_eq!(out, [1.0, f32::NEG_INFINITY]);
        assert_eq!(m.verify(b"a", b"b").unwrap(), [0, 0x63]);
        assert!(m.greedy(b"a", 9).unwrap().is_empty());
        m.finish().unwrap();
    }

    #[test]
    fn different_input_or_order_fails() {
        let r = Record::parse(SAMPLE).unwrap();
        let mut m = ReplayModel::new(r.sequences[0].calls.clone());
        assert_eq!(m.verify(b"a", b"b"), Err(LmError::Failed(MISMATCH)));
        assert!(m.finish().is_err());
        let mut m = ReplayModel::new(r.sequences[0].calls.clone());
        m.score("あ".as_bytes(), &["亜".as_bytes().to_vec(), Vec::new()])
            .unwrap();
        assert!(m.finish().unwrap_err().contains("3 件のうち 1 件"));
    }
}
