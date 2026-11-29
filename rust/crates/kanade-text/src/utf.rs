//! UTF-16 と UTF-8 の行き来を Java（Kotlin/JVM）と同じにする

use crate::u16str::U16String;

/// Kotlin の `String.encodeToByteArray()`（JVM）と同じ: 片割れの代用対は `?`（0x3F）1 バイトにする。
/// `String::from_utf16_lossy` は U+FFFD（3 バイト）にするので使わない（設計 8 章 3）
pub fn utf16_to_utf8_java(s: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3);
    let mut buf = [0u8; 4];
    for r in char::decode_utf16(s.iter().copied()) {
        match r {
            Ok(c) => out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes()),
            Err(_) => out.push(b'?'),
        }
    }
    out
}

/// Kotlin の `ByteArray.decodeToString()`（JVM）に当たる。壊れたバイト列は U+FFFD にする
/// （U+FFFD の個数は Java と違いうるが、呼ぶ側は「U+FFFD を含むか」だけを見る）
pub fn utf8_to_utf16_lossy(b: &[u8]) -> U16String {
    String::from_utf8_lossy(b).encode_utf16().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::u16str::u16s;

    #[test]
    fn lone_surrogates_become_question_marks() {
        let mut s = u16s("あ😀");
        assert_eq!(utf16_to_utf8_java(&s), "あ😀".as_bytes());
        // 前半だけ・後半だけ・後半が先
        s = vec![0xD83D];
        assert_eq!(utf16_to_utf8_java(&s), b"?");
        s = vec![0xDE00, 0x3042];
        assert_eq!(utf16_to_utf8_java(&s), "?あ".as_bytes());
        s = vec![0xDE00, 0xD83D];
        assert_eq!(utf16_to_utf8_java(&s), b"??");
    }

    #[test]
    fn decode_marks_broken_bytes() {
        assert_eq!(utf8_to_utf16_lossy("漢".as_bytes()), u16s("漢"));
        assert!(utf8_to_utf16_lossy(&"漢".as_bytes()[..2]).contains(&0xFFFD));
        assert!(utf8_to_utf16_lossy(&[]).is_empty());
    }
}
