//! エンジンの単体試験（共通試験に書けないもの・約束）

use kanade_dict::{EmojiShortcodes, Snippets};
use kanade_engine::*;
use kanade_text::{lossy, u16s};
use std::sync::Arc;

fn engine(settings: EngineSettings) -> Engine {
    let mut e = Engine::new(
        settings,
        Some(Arc::new(FakeSource::new(true))),
        EmojiShortcodes::default_table(),
    );
    e.set_snippets(Snippets::parse("-> →\n@@ me@example.com\n"));
    e.handle(KeyInput::SetJapanese(true), 0);
    e
}

fn typ(e: &mut Engine, s: &str) -> Vec<ImeCommand> {
    u16s(s)
        .into_iter()
        .flat_map(|c| e.handle(KeyInput::Text(c), 0).commands)
        .collect()
}

/// 左文脈の takeLast(40) が絵文字（代用対）を割ると、片割れがそのまま依頼の left に入る（Kotlin の takeLast と同じ。
/// UTF-8 にするときの 0x3F は kanade-lm の仕事。設計 8 章 3）
#[test]
fn left_context_split_keeps_lone_surrogate_like_kotlin() {
    let mut e = engine(EngineSettings::default());
    // 39 単位の文脈の後ろに 🚀（2 単位）を確定すると 41 単位になり、先頭の 1 単位を落とす
    e.set_context(u16s(&"あ".repeat(39)), Vec::new());
    typ(&mut e, ":rocket:");
    assert_eq!(e.left_context().len(), MAX_CONTEXT);
    assert_eq!(lossy(&e.left_context()[37..]), "あ🚀");
    // 🚀 の後ろに 38 単位、さらに 1 文字確定すると、🚀 の前半だけを落として後半が先頭に残る
    // ライブ変換を切って「あ」（1 単位）だけを確定する
    e.set_settings(EngineSettings {
        live_conversion: false,
        ..Default::default()
    });
    e.set_context(u16s(&format!("🚀{}", "い".repeat(38))), Vec::new());
    typ(&mut e, "a");
    e.commit_all("focus", 0);
    e.set_settings(EngineSettings::default());
    let left = e.left_context().to_vec();
    assert_eq!(left.len(), MAX_CONTEXT);
    assert_eq!(
        left[0], 0xDE80,
        "片割れの後半（🚀 = D83D DE80 の後ろ）が先頭に残る"
    );
    let cmds = typ(&mut e, "ka");
    let req = cmds.iter().find_map(|c| match c {
        ImeCommand::RequestRerank { left_context, .. } => Some(left_context.clone()),
        _ => None,
    });
    assert_eq!(req.unwrap()[0], 0xDE80);
}

/// Backspace で読みを空にしても reset しない（設計 8 章 1 の残り香）。古い答えが絵文字の名前の最中に届くと書き換えを出す
#[test]
fn stale_answer_during_emoji_rewrites_composition() {
    let mut e = engine(EngineSettings::default());
    let id = typ(&mut e, "a")
        .iter()
        .find_map(|c| match c {
            ImeCommand::RequestRerank { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap();
    e.handle(KeyInput::Backspace, 0);
    typ(&mut e, ":r");
    let out = e.on_reranked(id, vec![u16s("<あ>"), u16s("{あ}")], 0);
    assert_eq!(out, vec![ImeCommand::compose(u16s(":r"))]);
}

/// でたらめなキーの列で落ちないことと、約束（変換中なら未確定がある・未確定がなければ空）。Kotlin の FuzzTest と同じ形
#[test]
fn random_key_sequences_keep_invariants() {
    let mut keys: Vec<KeyInput> = u16s("aiueokstnhmyrwgzdbpcjfvlxq-,.'[]/~1239!@>:")
        .into_iter()
        .map(KeyInput::Text)
        .collect();
    keys.extend([
        KeyInput::Backspace,
        KeyInput::DeleteForward,
        KeyInput::Enter,
        KeyInput::Space,
        KeyInput::ShiftSpace,
        KeyInput::Escape,
        KeyInput::Up,
        KeyInput::Down,
        KeyInput::Left,
        KeyInput::Right,
        KeyInput::Home,
        KeyInput::End,
        KeyInput::ShiftLeft,
        KeyInput::ShiftRight,
        KeyInput::ToggleJapanese,
        KeyInput::Other,
        KeyInput::Tab,
        KeyInput::SelectCandidate(0),
        KeyInput::SelectCandidate(2),
        KeyInput::SelectCandidate(7),
        KeyInput::ReplaceLast {
            text: u16s("が"),
            count: 1,
        },
    ]);
    keys.extend(WidthTarget::ALL.map(KeyInput::ConvertWidth));
    let mut seed: u64 = 20261127;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for run in 0..2000 {
        let mut e = engine(EngineSettings {
            live_conversion: run % 3 != 0,
            prediction: run % 4 == 0,
            ..Default::default()
        });
        let mut pending: Vec<(i64, Vec<Vec<u16>>)> = Vec::new();
        for _ in 0..60 {
            let k = keys[next(keys.len())].clone();
            let r = e.handle(k.clone(), 0);
            for c in &r.commands {
                if let ImeCommand::RequestRerank { id, candidates, .. } = c {
                    pending.push((*id, candidates.clone()));
                }
            }
            if !pending.is_empty() && next(3) == 0 {
                let (id, mut cands) = pending.remove(next(pending.len()));
                cands.reverse();
                e.on_reranked(id, cands, 0);
            }
            if e.is_converting() {
                assert!(e.is_composing(), "変換中なのに未確定がない: {k:?}");
            }
            if !e.is_composing() && e.japanese() {
                assert!(
                    e.composing_text().is_empty(),
                    "未確定がないのに文字がある: {k:?}"
                );
            }
        }
        e.commit_all("focus", 0);
        assert!(!e.is_composing());
    }
}

/// 1 文字だけの間はライブ変換しない（本人の指示 2026-12-03。Kotlin の LiveConversionTest.oneCharacterStaysKanaUntilTheSecond）
#[test]
fn one_character_stays_kana_until_the_second() {
    let mut e = engine(EngineSettings::default());
    typ(&mut e, "ka");
    assert_eq!(lossy(&e.composing_text()), "か");
    typ(&mut e, "n");
    assert_eq!(lossy(&e.composing_text()), "かn", "n は綴りの途中で、読みはまだ 1 文字");
    typ(&mut e, "n");
    assert_eq!(lossy(&e.composing_text()), "{かん}");
    // Backspace で 1 文字に戻ると、かなに戻る
    e.handle(KeyInput::Backspace, 0);
    assert_eq!(lossy(&e.composing_text()), "か");
    // Enter で確定すると、見えているかなのまま
    let out = e.handle(KeyInput::Enter, 0).commands;
    assert!(out.contains(&ImeCommand::Commit(u16s("か"))), "{out:?}");
}
