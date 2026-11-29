//! zenz v3 のプロンプトの組み立て（Kotlin の `ZenzModel.prompt`・`normalize`・`profilePart`）。
//! `<プロフィール><左文脈><右文脈><読み（カタカナ）><出力></s>`（azooKey の ZenzPromptBuilder と同じ並び）。
//! 長さはすべて UTF-16 の単位で数える（`takeLast(40)` が絵文字を割ると片割れが残る。UTF-8 にするときに `?` になる）

use kanade_text::width::to_katakana;
use kanade_text::U16String;

/// 左の文脈（と右の文脈）の長さの上限
pub const MAX_LEFT_CONTEXT: usize = 40;
/// プロフィールの長さの上限（azooKey の ZenzPromptBuilder と同じ）
pub const MAX_PROFILE: usize = 25;

/// 読みの始まり（U+EE00）
pub const READING_MARK: u16 = 0xEE00;
/// 変換の始まり（U+EE01）
pub const OUTPUT_MARK: u16 = 0xEE01;
/// 左の文脈の始まり（U+EE02）
pub const LEFT_MARK: u16 = 0xEE02;
/// プロフィールの始まり（U+EE03）
pub const PROFILE_MARK: u16 = 0xEE03;
/// 右の文脈の始まり（U+EE07）
pub const RIGHT_MARK: u16 = 0xEE07;

/// トークナイザは半角スペースと改行を [UNK] にするので、全角スペースに替え、改行は消す
pub fn normalize(text: &[u16]) -> U16String {
    text.iter()
        .filter(|&&c| c != 0x0A && c != 0x0D)
        .map(|&c| if c == 0x20 { 0x3000 } else { c })
        .collect()
}

fn take(s: &[u16], n: usize) -> &[u16] {
    &s[..s.len().min(n)]
}

fn take_last(s: &[u16], n: usize) -> &[u16] {
    &s[s.len() - s.len().min(n)..]
}

fn is_ws(c: u16) -> bool {
    char::from_u32(c as u32).is_some_and(kanade_dict::user::is_kotlin_whitespace)
}

/// Kotlin の `String.trim()`（UTF-16 の単位ごとに `Char.isWhitespace()`）
fn trim(s: &[u16]) -> &[u16] {
    let start = s.iter().position(|&c| !is_ws(c)).unwrap_or(s.len());
    let end = s.iter().rposition(|&c| !is_ws(c)).map_or(start, |i| i + 1);
    &s[start..end]
}

/// プロフィールは左文脈より前に置く（v3 の並び: プロフィール・話題・文体・設定・左文脈・右文脈・入力）
pub fn profile_part(profile: &[u16]) -> U16String {
    let p = normalize(trim(profile));
    let p = take(&p, MAX_PROFILE);
    if p.is_empty() {
        Vec::new()
    } else {
        let mut out = vec![PROFILE_MARK];
        out.extend_from_slice(p);
        out
    }
}

/// 読みを変換するプロンプト（出力の前まで）
pub fn prompt(left: &[u16], reading: &[u16], right: &[u16], profile: &[u16]) -> U16String {
    let left = normalize(left);
    let left = take_last(&left, MAX_LEFT_CONTEXT);
    let right = normalize(right);
    let right = take(&right, MAX_LEFT_CONTEXT);
    let mut out = profile_part(profile);
    if !left.is_empty() {
        out.push(LEFT_MARK);
        out.extend_from_slice(left);
    }
    if !right.is_empty() {
        out.push(RIGHT_MARK);
        out.extend_from_slice(right);
    }
    out.push(READING_MARK);
    out.extend(to_katakana(&normalize(reading)));
    out.push(OUTPUT_MARK);
    out
}

/// 予測の候補（読みと表記の組）を比べるプロンプト（左文脈と読みの始まりの印まで。Kotlin の `scoreReadings`）
pub fn readings_prompt(left: &[u16], profile: &[u16]) -> U16String {
    let left = normalize(left);
    let left = take_last(&left, MAX_LEFT_CONTEXT);
    let mut out = profile_part(profile);
    if !left.is_empty() {
        out.push(LEFT_MARK);
        out.extend_from_slice(left);
    }
    out.push(READING_MARK);
    out
}

/// [`readings_prompt`] に続ける候補: 読み（カタカナ）・変換の始まりの印・変換
pub fn reading_item(reading: &[u16], output: &[u16]) -> U16String {
    let mut out = to_katakana(&normalize(reading));
    out.push(OUTPUT_MARK);
    out.extend(normalize(output));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::u16s;

    #[test]
    fn prompt_layout() {
        let p = prompt(
            &u16s("前の\n文 だ"),
            &u16s("きょう"),
            &u16s("後ろ"),
            &u16s("  技術 "),
        );
        assert_eq!(
            p,
            u16s("\u{EE03}技術\u{EE02}前の文　だ\u{EE07}後ろ\u{EE00}キョウ\u{EE01}")
        );
        assert_eq!(
            prompt(&[], &u16s("あ"), &[], &[]),
            u16s("\u{EE00}ア\u{EE01}")
        );
    }

    #[test]
    fn left_is_cut_in_utf16_units() {
        // 絵文字が 40 単位の境をまたぐと、後半の片割れが残る（UTF-8 にするときに ? になる）
        let mut left = u16s("あ😀");
        left.extend(std::iter::repeat(0x3044).take(37));
        left.extend(u16s("😀"));
        assert_eq!(left.len(), 42);
        let p = prompt(&left, &u16s("あ"), &[], &[]);
        assert_eq!(p[0], LEFT_MARK);
        assert_eq!(p[1], 0xDE00);
        assert_eq!(p.len(), 1 + 40 + 1 + 1 + 1);
        let bytes = kanade_text::utf16_to_utf8_java(&p);
        assert_eq!(&bytes[3..4], b"?");
    }

    #[test]
    fn profile_is_trimmed_and_cut() {
        assert!(profile_part(&u16s(" \u{3000} ")).is_empty());
        let long: U16String = std::iter::repeat(0x3042).take(30).collect();
        assert_eq!(profile_part(&long).len(), 1 + MAX_PROFILE);
    }

    #[test]
    fn readings_prompt_layout() {
        assert_eq!(
            readings_prompt(&u16s("左"), &[]),
            u16s("\u{EE02}左\u{EE00}")
        );
        assert_eq!(
            reading_item(&u16s("きょう"), &u16s("今日 は")),
            u16s("キョウ\u{EE01}今日　は")
        );
    }
}
