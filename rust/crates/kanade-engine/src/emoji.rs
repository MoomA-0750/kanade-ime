//! 絵文字の名前（`:rocket` → 🚀）。Kotlin の `handleEmoji` ほか。打ち直し（replay）は `handle_japanese` を呼び直し、
//! `squash` で最後の入力中の文字と並べ替えの依頼だけを残す

use crate::engine::*;
use crate::types::*;
use kanade_dict::emoji::is_name_char;
use kanade_text::U16String;

const MAX_RECENT: usize = 30;

impl Engine {
    fn em(&self) -> &EmojiState {
        match &self.phase {
            Phase::Emoji(e) => e,
            _ => unreachable!("絵文字の名前を打っていない"),
        }
    }

    fn em_mut(&mut self) -> &mut EmojiState {
        match &mut self.phase {
            Phase::Emoji(e) => e,
            _ => unreachable!("絵文字の名前を打っていない"),
        }
    }

    /// `c` で絵文字の名前を打ち始めるか。`:` を、英数字の直後でないところで打ったとき
    pub(crate) fn starts_emoji(&self, c: u16, before: Option<u16>) -> bool {
        let st = &self.s.settings;
        c == st.emoji_lead_char()
            && st.emoji_shortcodes
            && !self.s.replaying_emoji
            && !self.emoji.is_empty()
            && !matches!(before, Some(b) if is_ascii_alnum(b))
    }

    pub(crate) fn start_emoji(&mut self) -> EngineResult {
        debug_assert!(!self.is_converting(), "絵文字は変換中には始まらない");
        let lead = vec![self.s.settings.emoji_lead_char()];
        self.phase = Phase::Emoji(EmojiState {
            lead: lead.clone(),
            query: Vec::new(),
            matches: Vec::new(),
            selected: 0,
        });
        done(vec![ImeCommand::compose(lead)])
    }

    pub(crate) fn end_emoji(&mut self) {
        if matches!(self.phase, Phase::Emoji(_)) {
            self.phase = Phase::Typing;
        }
    }

    fn lead_done(&self) -> bool {
        let need = if self.s.settings.emoji_prefix_twice {
            2
        } else {
            1
        };
        self.em().lead.len() >= need
    }

    /// いまの名前に合う絵文字を出す。合うものがなければ、絵文字の名前ではなかったとして打ち直す
    fn emoji_view(&mut self) -> EngineResult {
        let q = self.em().query.clone();
        let was_shown = !self.em().matches.is_empty();
        let matches = self.emoji.search(&q, &self.s.emoji_recent, EMOJI_LIMIT);
        {
            let e = self.em_mut();
            e.matches = matches;
            e.selected = 0;
        }
        if !q.is_empty() && self.em().matches.is_empty() {
            return done(self.replay_emoji(Some(was_shown)));
        }
        let mut cmds = vec![ImeCommand::compose(self.composing_text())];
        if self.em().matches.is_empty() {
            if was_shown {
                cmds.push(ImeCommand::HideCandidates);
            } else {
                return done(cmds);
            }
        } else {
            cmds.push(self.emoji_candidates());
        }
        done(cmds)
    }

    fn emoji_candidates(&self) -> ImeCommand {
        let e = self.em();
        let lead_char = self.s.settings.emoji_lead_char();
        ImeCommand::ShowCandidates {
            candidates: e.matches.iter().map(|m| m.emoji.clone()).collect(),
            selected: e.selected as i32,
            anchor_offset: 0,
            labels: e
                .matches
                .iter()
                .map(|m| Some(cat(&[&e.lead, &m.name, &[lead_char]])))
                .collect(),
            prediction: false,
        }
    }

    fn commit_emoji(&mut self, e: U16String) -> EngineResult {
        self.end_emoji();
        self.s.emoji_recent.retain(|x| *x != e);
        self.s.emoji_recent.insert(0, e.clone());
        self.s.emoji_recent.truncate(MAX_RECENT);
        self.append_left(&e);
        self.log_commit(&e, "emoji", &[], None);
        self.clear_log_input();
        self.s.direct_typed.clear();
        done(vec![ImeCommand::Commit(e), ImeCommand::HideCandidates])
    }

    /// 絵文字の名前ではなかった: `:` から打った文字を、ふつうに打ったのと同じに入れ直す
    /// （日本語入力中はかなの入力に、直接入力ではそのまま確定）。`shown` の既定は「候補を出していたか」
    fn replay_emoji(&mut self, shown: Option<bool>) -> Vec<ImeCommand> {
        let shown = shown.unwrap_or_else(|| !self.em().matches.is_empty());
        let text = self.composing_text();
        self.end_emoji();
        let mut cmds = Vec::new();
        if shown {
            cmds.push(ImeCommand::HideCandidates);
        }
        if self.s.japanese {
            self.s.replaying_emoji = true;
            for &c in &text {
                cmds.extend(self.handle_japanese(KeyInput::Text(c)).commands);
            }
            self.s.replaying_emoji = false;
        } else {
            cmds.push(ImeCommand::Commit(text.clone()));
            self.s.direct_typed = text;
        }
        squash(cmds)
    }

    /// 打ち直してから、`input` をふつうに扱う
    fn replay_then(&mut self, input: KeyInput) -> EngineResult {
        let mut before = self.replay_emoji(None);
        let rest = if self.s.japanese {
            self.handle_japanese(input)
        } else {
            self.handle_direct(input)
        };
        before.extend(rest.commands);
        EngineResult::new(squash(before), rest.consumed)
    }

    fn emoji_move(&mut self, step: i64) -> EngineResult {
        let e = self.em_mut();
        e.selected = (e.selected as i64 + step).rem_euclid(e.matches.len() as i64) as usize;
        done(vec![self.emoji_candidates()])
    }

    /// `:` から絵文字の名前を打っているときのキー
    pub(crate) fn handle_emoji(&mut self, input: KeyInput) -> EngineResult {
        let q = self.em().query.clone();
        let has = !self.em().matches.is_empty();
        match input {
            KeyInput::Text(c) => {
                let lead = self.s.settings.emoji_lead_char();
                let typed = cat(&[&self.em().lead, &q, &[c]]);
                // スニペットのキーを先に見る（`:)` などを登録していれば、そちら）
                if let Some((key, output)) = self
                    .s
                    .snippets
                    .match_suffix(&typed)
                    .map(|(k, v)| (k.to_vec(), v.to_vec()))
                {
                    let shown = has;
                    self.end_emoji();
                    let head = typed[..typed.len() - key.len()].to_vec();
                    self.append_left(&cat(&[&head, &output]));
                    let mut cmds = Vec::new();
                    if !head.is_empty() {
                        cmds.push(ImeCommand::Commit(head.clone()));
                    }
                    cmds.push(ImeCommand::Commit(output));
                    if shown {
                        cmds.push(ImeCommand::HideCandidates);
                    }
                    if head.is_empty() {
                        cmds.push(ImeCommand::compose(Vec::new()));
                    }
                    return done(cmds);
                }
                if !self.lead_done() {
                    // 2 回打つ設定の、2 回目の入り口の文字。ほかの文字なら、ふつうの文字として打ち直す
                    return if c == lead {
                        self.em_mut().lead.push(c);
                        done(vec![ImeCommand::compose(self.composing_text())])
                    } else {
                        self.replay_then(input)
                    };
                }
                let digit = (0x31..=0x39).contains(&c);
                if digit && has && !self.emoji.has_name_starting_with(&cat(&[&q, &[c]])) {
                    // 名前の続きにならない数字は、候補の番号（いま見えている頁の中）
                    let e = self.em();
                    let index = e.selected / PAGE as usize * PAGE as usize + (c - 0x31) as usize;
                    return if index < e.matches.len() {
                        let emoji = e.matches[index].emoji.clone();
                        self.commit_emoji(emoji)
                    } else {
                        done(Vec::new())
                    };
                }
                if is_name_char(c) {
                    self.em_mut().query.push(c);
                    return self.emoji_view();
                }
                if c == lead && !q.is_empty() {
                    let e = self.emoji.exact(&q).map(|x| x.to_vec()).or_else(|| {
                        self.em()
                            .matches
                            .get(self.em().selected)
                            .map(|m| m.emoji.clone())
                    });
                    return match e {
                        Some(e) => self.commit_emoji(e),
                        None => self.replay_then(input),
                    };
                }
                self.replay_then(input)
            }
            KeyInput::Backspace => {
                if q.is_empty() && self.em().lead.len() > 1 {
                    self.em_mut().lead.pop();
                    done(vec![ImeCommand::compose(self.composing_text())])
                } else if q.is_empty() {
                    self.end_emoji();
                    done(vec![ImeCommand::compose(Vec::new())])
                } else {
                    self.em_mut().query.pop();
                    self.emoji_view()
                }
            }
            KeyInput::Enter => {
                if has {
                    let e = self.em().matches[self.em().selected].emoji.clone();
                    self.commit_emoji(e)
                } else {
                    self.replay_then(input)
                }
            }
            // 直接入力の Space は、絵文字にせず空白を入れる（`:p ` のような顔文字のため）
            KeyInput::Space => {
                if has && self.s.japanese {
                    self.emoji_move(1)
                } else {
                    self.replay_then(input)
                }
            }
            KeyInput::Down | KeyInput::Tab => {
                if has {
                    self.emoji_move(1)
                } else {
                    self.replay_then(input)
                }
            }
            KeyInput::ShiftSpace | KeyInput::Up => {
                if has {
                    self.emoji_move(-1)
                } else {
                    self.replay_then(input)
                }
            }
            KeyInput::SelectCandidate(i) => {
                if i >= 0 && (i as usize) < self.em().matches.len() {
                    let e = self.em().matches[i as usize].emoji.clone();
                    self.commit_emoji(e)
                } else {
                    done(Vec::new())
                }
            }
            KeyInput::Escape => {
                let cmds = self.replay_emoji(None);
                done(if cmds.is_empty() {
                    vec![ImeCommand::compose(Vec::new())]
                } else {
                    cmds
                })
            }
            KeyInput::Other => EngineResult::new(self.commit_all_inner("other"), false),
            _ => self.replay_then(input),
        }
    }
}

/// 打ち直しで 1 文字ずつ出た操作を、最後の形だけにする（入力中の文字の書き換えと並べ替えの依頼は、最後のものだけが要る）
fn squash(cmds: Vec<ImeCommand>) -> Vec<ImeCommand> {
    let last_compose = cmds
        .iter()
        .rposition(|c| matches!(c, ImeCommand::SetComposing { .. }));
    let last_rerank = cmds
        .iter()
        .rposition(|c| matches!(c, ImeCommand::RequestRerank { .. }));
    cmds.into_iter()
        .enumerate()
        .filter(|(i, c)| match c {
            ImeCommand::SetComposing { .. } => Some(*i) == last_compose,
            ImeCommand::RequestRerank { .. } => Some(*i) == last_rerank,
            _ => true,
        })
        .map(|(_, c)| c)
        .collect()
}
