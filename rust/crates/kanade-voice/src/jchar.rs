//! Java・Kotlin の `Char` の判定（UTF-16 の 1 単位）の写し。Rust の `char` の判定は範囲が違うので使わない。

/// Kotlin の `Char.isWhitespace()`（Java の `isWhitespace` か `isSpaceChar`）
pub fn is_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D | 0x1C..=0x1F | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000
    )
}

/// Java の `Character.isDigit(char)`（BMP の Nd。各区間の 0 の位置から 10 字）。JDK 21（Unicode 15）の表
pub fn is_digit(c: u16) -> bool {
    const ZEROS: [u16; 37] = [
        0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6, 0x0D66, 0x0DE6, 0x0E50, 0x0ED0,
        0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900,
        0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    ZEROS.iter().any(|&z| (z..z + 10).contains(&c))
}

/// Kotlin の `String.trim()`（両端の `isWhitespace` を落とす）
pub fn trim(s: &[u16]) -> &[u16] {
    trim_end(trim_start(s))
}

/// Kotlin の `trimStart()`
pub fn trim_start(s: &[u16]) -> &[u16] {
    let n = s.iter().take_while(|&&c| is_whitespace(c)).count();
    &s[n..]
}

/// Kotlin の `trimEnd()`
pub fn trim_end(s: &[u16]) -> &[u16] {
    let n = s.iter().rev().take_while(|&&c| is_whitespace(c)).count();
    &s[..s.len() - n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_digit() {
        assert!(is_whitespace(0x3000) && is_whitespace(0xA0) && is_whitespace(0x20));
        assert!(!is_whitespace(0x85) && !is_whitespace('あ' as u16));
        assert!(is_digit('7' as u16) && is_digit('９' as u16) && !is_digit('漢' as u16) && !is_digit(0xFF1A));
        assert_eq!(trim(&[0x3000, 0x61, 0x20]), &[0x61]);
    }
}
