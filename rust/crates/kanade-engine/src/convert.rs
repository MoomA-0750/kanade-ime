//! 変換中（文節・resize・文節の並べ替え・選ぶ・学習・ラベル）。Kotlin の `handleConverting` ほか

use crate::engine::*;
use crate::types::*;
use kanade_text::U16String;

impl Engine {
    pub(crate) fn conv(&self) -> &Conv {
        match &self.phase {
            Phase::Converting(cv) => cv,
            _ => unreachable!("変換中でない"),
        }
    }

    pub(crate) fn conv_mut(&mut self) -> &mut Conv {
        match &mut self.phase {
            Phase::Converting(cv) => cv,
            _ => unreachable!("変換中でない"),
        }
    }

    pub(crate) fn handle_converting(&mut self, input: KeyInput) -> EngineResult {
        let mut cmds = Vec::new();
        // Kotlin は最初に選んでいた文節を掴んだまま進む（choose の中で焦点が動いても、選ぶのはこの文節）
        let f0 = self.conv().focus;
        match input {
            KeyInput::SelectCandidate(i) => {
                if i >= 0 && (i as usize) < self.conv().segs[f0].candidates.len() {
                    if let Some(r) = self.choose(f0, i as usize, &mut cmds) {
                        return r;
                    }
                }
            }
            KeyInput::Text(c) => {
                // 1〜9 は、いま見えている頁（9 件ずつ）の中の番号
                let digit = c as i32 - b'1' as i32;
                let seg = &self.conv().segs[f0];
                let index = seg.selected as i32 / PAGE * PAGE + digit;
                let len = seg.candidates.len() as i32;
                if (0..PAGE).contains(&digit) && index < len {
                    if let Some(r) = self.choose(f0, index as usize, &mut cmds) {
                        return r;
                    }
                } else if (0..PAGE).contains(&digit) {
                    // 候補のない番号は無視する
                    return done(Vec::new());
                } else {
                    // 変換中に文字を打ったら、いまの変換を確定して次の入力を始める
                    cmds.extend(self.commit_all_inner("typing"));
                    self.type_char(c);
                    if let Some(out) = self.expand_snippet() {
                        cmds.extend(out);
                        return done(cmds);
                    }
                    cmds.extend(self.refresh_candidates());
                    cmds.push(ImeCommand::compose(self.composing_text()));
                    return done(cmds);
                }
            }
            KeyInput::Space | KeyInput::Down | KeyInput::ShiftSpace | KeyInput::Up => {
                let step = if matches!(input, KeyInput::Space | KeyInput::Down) {
                    1
                } else {
                    -1
                };
                let seg = &mut self.conv_mut().segs[f0];
                seg.selected =
                    (seg.selected as i64 + step).rem_euclid(seg.candidates.len() as i64) as usize;
                seg.user_chosen = true;
            }
            KeyInput::Left | KeyInput::Right => {
                let last = self.conv().segs.len() as i64 - 1;
                let delta = if input == KeyInput::Left { -1 } else { 1 };
                let next = (f0 as i64 + delta).clamp(0, last) as usize;
                if next != f0 {
                    self.conv_mut().focus = next;
                    cmds.extend(self.request_segment_rerank());
                }
            }
            KeyInput::ShiftLeft => cmds.extend(self.resize(-1)),
            KeyInput::ShiftRight => cmds.extend(self.resize(1)),
            // 変換中の Home・End・Delete は何もしない
            KeyInput::Home | KeyInput::End | KeyInput::DeleteForward => {}
            KeyInput::Enter => return done(self.commit_all_inner("enter")),
            KeyInput::Escape => {
                if let Some(original) = self.c.reconvert_original.clone() {
                    // 再変換をやめたら、元の文字に戻す
                    self.reset_inner();
                    return done(vec![
                        ImeCommand::Commit(original),
                        ImeCommand::HideCandidates,
                    ]);
                }
                self.stop_converting(&mut cmds);
                cmds.push(ImeCommand::compose(self.composing_text()));
                return done(cmds);
            }
            KeyInput::Backspace => {
                self.stop_converting(&mut cmds);
                cmds.push(ImeCommand::compose(self.composing_text()));
                return done(cmds);
            }
            KeyInput::ConvertWidth(t) => {
                self.stop_converting(&mut cmds);
                self.convert_width(t);
                cmds.push(ImeCommand::compose(self.composing_text()));
                return done(cmds);
            }
            KeyInput::Other | KeyInput::Tab => {
                return EngineResult::new(self.commit_all_inner("other"), false)
            }
            // 変換中は置き換えない（確定してから、ふつうに打ち直してもらう）
            KeyInput::ReplaceLast { .. } => return done(Vec::new()),
            KeyInput::SetJapanese(_) | KeyInput::ToggleJapanese => unreachable!("handle で扱う"),
        }
        cmds.extend(self.conversion_view());
        done(cmds)
    }

    /// 候補を選んで次の文節へ進む（文節が 1 つなら確定）。数字キーと指で選んだとき
    fn choose(
        &mut self,
        f0: usize,
        index: usize,
        cmds: &mut Vec<ImeCommand>,
    ) -> Option<EngineResult> {
        {
            let seg = &mut self.conv_mut().segs[f0];
            seg.selected = index;
            seg.user_chosen = true;
        }
        if self.conv().segs.len() == 1 {
            return Some(done(self.commit_all_inner("select")));
        }
        if self.conv().focus < self.conv().segs.len() - 1 {
            self.conv_mut().focus += 1;
            cmds.extend(self.request_segment_rerank());
        }
        None
    }

    /// 変換中の未確定文字列と候補の帯
    pub(crate) fn conversion_view(&self) -> Vec<ImeCommand> {
        let Phase::Converting(cv) = &self.phase else {
            return Vec::new();
        };
        let seg = &cv.segs[cv.focus];
        let labels = match &self.source {
            Some(src) => {
                let l: Vec<Option<U16String>> = seg
                    .candidates
                    .iter()
                    .map(|c| src.label_for(&seg.reading, c))
                    .collect();
                if l.iter().any(|x| x.is_some()) {
                    l
                } else {
                    Vec::new()
                }
            }
            None => Vec::new(),
        };
        vec![
            ImeCommand::SetComposing {
                text: self.composing_text(),
                segment_lengths: cv.segs.iter().map(|s| s.surface().len() as i32).collect(),
                focused: cv.focus as i32,
                cursor: -1,
            },
            ImeCommand::ShowCandidates {
                candidates: seg.candidates.clone(),
                selected: seg.selected as i32,
                anchor_offset: cv.segs[..cv.focus]
                    .iter()
                    .map(|s| s.surface().len() as i32)
                    .sum(),
                labels,
                prediction: false,
            },
        ]
    }

    /// 変換を始める。ライブ変換の 1 位（並べ替え済みならその結果）の文節分けをそのまま使う
    pub(crate) fn start_conversion(&mut self) -> Vec<ImeCommand> {
        self.flush_pending();
        let mut cmds = self.refresh_candidates();
        let Some(source) = self.source.clone() else {
            return cmds;
        };
        let Some(top) = self.c.candidates.first().cloned() else {
            return cmds;
        };
        let reading = self.reading();
        let conv = self.conversion_of(&top).unwrap_or_else(|| {
            Conversion::new(vec![Segment {
                reading: reading.clone(),
                surface: top.clone(),
            }])
        });
        let count = self.s.settings.candidate_count;
        let segs: Vec<Seg> = conv
            .segments
            .iter()
            .map(|s| new_seg(&s.reading, &s.surface, source.as_ref(), count))
            .collect();
        debug_assert!(!segs.is_empty(), "変換中なら文節がある");
        self.phase = Phase::Converting(Conv {
            segs,
            focus: 0,
            seg_rerank: None,
        });
        // 変換をやめて戻ったときは末尾から
        self.c.caret = self.c.units.len();
        self.c.show_reading = false;
        cmds.extend(self.request_segment_rerank());
        cmds
    }

    /// 選んでいる文節を縮める・伸ばす。後ろの文節は引き直す
    pub(crate) fn resize(&mut self, delta: i64) -> Vec<ImeCommand> {
        let Some(source) = self.source.clone() else {
            return Vec::new();
        };
        let all = self.reading();
        let count = self.s.settings.candidate_count;
        let cv = self.conv();
        let focus = cv.focus;
        let start: usize = cv.segs[..focus].iter().map(|s| s.reading.len()).sum();
        let old_len = cv.segs[focus].reading.len() as i64;
        let max = all.len() as i64 - start as i64;
        assert!(max >= 1, "Kotlin の coerceIn は min > max で落ちる");
        let new_len = (old_len + delta).clamp(1, max);
        if new_len == old_len {
            return Vec::new();
        }
        self.s.log.resize += 1;
        let new_len = new_len as usize;
        let head = all[start..start + new_len].to_vec();
        let rest = all[start + new_len..].to_vec();
        let head_pinned = source.pinned(&head);
        let mut head_cands = distinct(
            head_pinned
                .iter()
                .cloned()
                .chain(source.segment_candidates(&head, count)),
        );
        if head_cands.is_empty() {
            head_cands.push(head.clone());
        }
        let mut tail = vec![Seg::new(head, head_cands, head_pinned)];
        if !rest.is_empty() {
            let conv = source
                .convert(&rest, 1)
                .into_iter()
                .next()
                .unwrap_or_else(|| {
                    Conversion::new(vec![Segment {
                        reading: rest.clone(),
                        surface: rest.clone(),
                    }])
                });
            for s in &conv.segments {
                tail.push(new_seg(&s.reading, &s.surface, source.as_ref(), count));
            }
        }
        let cv = self.conv_mut();
        cv.segs.truncate(focus);
        cv.segs.extend(tail);
        self.request_segment_rerank()
    }

    /// 選んでいる文節の候補を、前後の文節を付けた文として言語モデルに並べ替えてもらう
    pub(crate) fn request_segment_rerank(&mut self) -> Vec<ImeCommand> {
        let count = self.s.settings.candidate_count.max(0) as usize;
        let cv = self.conv();
        let focus = cv.focus;
        let seg = &cv.segs[focus];
        if seg.reranked || seg.candidates.len() < 2 {
            return Vec::new();
        }
        let prefix: U16String = cv.segs[..focus]
            .iter()
            .flat_map(|s| s.surface().iter().copied())
            .collect();
        let suffix: U16String = cv.segs[focus + 1..]
            .iter()
            .flat_map(|s| s.surface().iter().copied())
            .collect();
        let sentences: Vec<U16String> = seg
            .candidates
            .iter()
            .take(count)
            .map(|c| cat(&[&prefix, c, &suffix]))
            .collect();
        self.s.request_id += 1;
        let id = self.s.request_id;
        let reading = self.reading();
        let key = RerankKey {
            left: self.s.left_context.clone(),
            reading: reading.clone(),
            candidates: sentences.clone(),
            right: self.s.right_context.clone(),
        };
        if let Some(cached) = self.s.rerank_cache.get(&key).cloned() {
            self.conv_mut().seg_rerank = None;
            self.c.pending_rerank = None;
            self.apply_segment_ranking(focus, &prefix, &suffix, &cached);
            return Vec::new();
        }
        self.conv_mut().seg_rerank = Some(SegRerank {
            id,
            index: focus,
            prefix,
            suffix,
        });
        let left = self.s.left_context.clone();
        vec![self.rerank_request(left, reading, sentences, false)]
    }

    /// 文節の並べ替えの結果（前後の文節を付けた文）を、その文節の候補に戻して入れる。入れたら true
    pub(crate) fn apply_segment_ranking(
        &mut self,
        index: usize,
        prefix: &[u16],
        suffix: &[u16],
        ranked: &[U16String],
    ) -> bool {
        let Some(seg) = self.conv_mut().segs.get_mut(index) else {
            return false;
        };
        let mapped: Vec<U16String> = ranked
            .iter()
            .filter(|r| {
                r.starts_with(prefix)
                    && r.ends_with(suffix)
                    && r.len() > prefix.len() + suffix.len()
            })
            .map(|r| r[prefix.len()..r.len() - suffix.len()].to_vec())
            .collect();
        if mapped.is_empty() {
            return false;
        }
        let current = seg.surface().to_vec();
        let moved = seg.selected != 0;
        seg.candidates = distinct(
            seg.pinned
                .iter()
                .cloned()
                .chain(mapped)
                .chain(std::mem::take(&mut seg.candidates)),
        );
        seg.selected = if moved {
            seg.candidates
                .iter()
                .position(|c| *c == current)
                .unwrap_or(0)
        } else {
            0
        };
        seg.reranked = true;
        true
    }

    pub(crate) fn stop_converting(&mut self, cmds: &mut Vec<ImeCommand>) {
        self.phase = Phase::Typing;
        self.c.show_reading = true;
        self.s.request_id += 1;
        cmds.push(ImeCommand::HideCandidates);
    }
}

pub(crate) fn new_seg(reading: &[u16], surface: &[u16], source: &dyn CandidateSource, count: i32) -> Seg {
    let pinned = source.pinned(reading);
    let candidates = distinct(
        pinned
            .iter()
            .cloned()
            .chain(std::iter::once(surface.to_vec()))
            .chain(source.segment_candidates(reading, count)),
    );
    Seg::new(reading.to_vec(), candidates, pinned)
}
