//! Windows の仮想キーを [`KeyInput`] へ写す（Kotlin の `WinKeyMapper`。Android 版の KeyMapper と同じ割り当て）。
//! US 配列でも JIS 配列でも、右 Alt の単押し・Ctrl+Space・変換/無変換・半角/全角でオン/オフする

use crate::protocol::Mods;
use kanade_engine::{KeyInput, WidthTarget};

/// 使う仮想キー（WinUser.h の値）
pub mod vk {
    pub const BACK: i32 = 0x08;
    pub const TAB: i32 = 0x09;
    pub const RETURN: i32 = 0x0D;
    pub const SHIFT: i32 = 0x10;
    pub const CONTROL: i32 = 0x11;
    pub const MENU: i32 = 0x12;
    pub const CAPITAL: i32 = 0x14;
    pub const KANA: i32 = 0x15;
    pub const IME_ON: i32 = 0x16;
    pub const KANJI: i32 = 0x19;
    pub const IME_OFF: i32 = 0x1A;
    pub const ESCAPE: i32 = 0x1B;
    pub const CONVERT: i32 = 0x1C;
    pub const NONCONVERT: i32 = 0x1D;
    pub const SPACE: i32 = 0x20;
    pub const PRIOR: i32 = 0x21;
    pub const NEXT: i32 = 0x22;
    pub const END: i32 = 0x23;
    pub const HOME: i32 = 0x24;
    pub const LEFT: i32 = 0x25;
    pub const UP: i32 = 0x26;
    pub const RIGHT: i32 = 0x27;
    pub const DOWN: i32 = 0x28;
    pub const DELETE: i32 = 0x2E;
    pub const R: i32 = 0x52;
    pub const LWIN: i32 = 0x5B;
    pub const RWIN: i32 = 0x5C;
    pub const APPS: i32 = 0x5D;
    pub const F1: i32 = 0x70;
    pub const F6: i32 = 0x75;
    pub const F7: i32 = 0x76;
    pub const F8: i32 = 0x77;
    pub const F9: i32 = 0x78;
    pub const F10: i32 = 0x79;
    pub const F12: i32 = 0x7B;
    pub const F13: i32 = 0x7C;
    /// US: ; と :、JIS: : と *
    pub const OEM_1: i32 = 0xBA;
    /// US: = と +、JIS: ; と +
    pub const OEM_PLUS: i32 = 0xBB;
    pub const NUMLOCK: i32 = 0x90;
    pub const SCROLL: i32 = 0x91;
    pub const LSHIFT: i32 = 0xA0;
    pub const RSHIFT: i32 = 0xA1;
    pub const LCONTROL: i32 = 0xA2;
    pub const RCONTROL: i32 = 0xA3;
    pub const LMENU: i32 = 0xA4;
    pub const RMENU: i32 = 0xA5;
    /// JIS: 英数（CapsLock）
    pub const OEM_ATTN: i32 = 0xF0;
    /// JIS: カタカナ/ひらがな
    pub const OEM_COPY: i32 = 0xF2;
    /// JIS: 半角/全角（押すたびに AUTO と ENLW が入れ替わる）
    pub const OEM_AUTO: i32 = 0xF3;
    pub const OEM_ENLW: i32 = 0xF4;
}

/// DLL から届いたキー。`vk` は Windows の仮想キー（右 Alt は DLL が RMENU に直して送る）、
/// `char` はそのときのキー配列での文字（ToUnicodeEx の結果。なければ 0）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WinKey {
    pub down: bool,
    pub vk: i32,
    pub char: i32,
    pub mods: i32,
    pub repeat: bool,
}

impl WinKey {
    pub fn shift(&self) -> bool {
        self.mods & Mods::SHIFT != 0
    }
    pub fn ctrl(&self) -> bool {
        self.mods & Mods::CTRL != 0
    }
    pub fn alt(&self) -> bool {
        self.mods & Mods::ALT != 0
    }
    pub fn win(&self) -> bool {
        self.mods & Mods::WIN != 0
    }
}

/// 日本語のオン/オフに使うキー（Android 版の ToggleTrigger と同じもの）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WinToggle {
    RightAltTap,
    CtrlSpace,
    F13,
}

impl WinToggle {
    pub const ALL: [WinToggle; 3] = [WinToggle::RightAltTap, WinToggle::CtrlSpace, WinToggle::F13];

    /// 設定・書き出しに書く名前（Kotlin の enum の名前）
    pub fn name(self) -> &'static str {
        match self {
            WinToggle::RightAltTap => "RIGHT_ALT_TAP",
            WinToggle::CtrlSpace => "CTRL_SPACE",
            WinToggle::F13 => "F13",
        }
    }

    /// 記録・設定の名前（Kotlin の enum の名前）
    pub fn parse(s: &str) -> Option<WinToggle> {
        match s {
            "RIGHT_ALT_TAP" => Some(WinToggle::RightAltTap),
            "CTRL_SPACE" => Some(WinToggle::CtrlSpace),
            "F13" => Some(WinToggle::F13),
            _ => None,
        }
    }
}

/// 入力中の Ctrl のキーの割り当て。PC は Android 版・MS-IME と同じ（Ctrl+U/I/O/P/T）、
/// MAC は macOS の日本語入力と同じ（Ctrl+J/K/L/;/:）。F6〜F10 はどちらでも使える
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStyle {
    Pc,
    Mac,
}

impl KeyStyle {
    pub fn name(self) -> &'static str {
        match self {
            KeyStyle::Pc => "PC",
            KeyStyle::Mac => "MAC",
        }
    }

    pub fn parse(s: &str) -> Option<KeyStyle> {
        match s {
            "PC" => Some(KeyStyle::Pc),
            "MAC" => Some(KeyStyle::Mac),
            _ => None,
        }
    }

    /// macOS では MAC、ほかは PC
    pub fn default_for_os() -> KeyStyle {
        if cfg!(target_os = "macos") {
            KeyStyle::Mac
        } else {
            KeyStyle::Pc
        }
    }
}

pub struct WinKeyMapper {
    pub triggers: Vec<WinToggle>,
    pub key_style: KeyStyle,
    /// 右 Alt を押してから、Alt と一緒にほかのキーを押したか。右 Alt を離したとき、これが false なら単押し。
    /// 「押した」を見て決めないのは、TSF に直接対応したアプリでは Alt を押したことが DLL に届かず、離したことだけが届くため
    alt_combo: bool,
}

const MODIFIERS: [i32; 14] = [
    vk::SHIFT, vk::CONTROL, vk::MENU, vk::LSHIFT, vk::RSHIFT, vk::LCONTROL, vk::RCONTROL, vk::LMENU,
    vk::LWIN, vk::RWIN, vk::CAPITAL, vk::NUMLOCK, vk::SCROLL, vk::APPS,
];

impl Default for WinKeyMapper {
    fn default() -> Self {
        WinKeyMapper { triggers: WinToggle::ALL.to_vec(), key_style: KeyStyle::Pc, alt_combo: false }
    }
}

impl WinKeyMapper {
    pub fn new() -> Self {
        Self::default()
    }

    fn has(&self, t: WinToggle) -> bool {
        self.triggers.contains(&t)
    }

    /// None なら IME は関与しない（修飾キー単体など）
    pub fn on_key_down(&mut self, key: &WinKey) -> Option<KeyInput> {
        let v = key.vk;
        if v == vk::RMENU {
            if !key.repeat {
                self.alt_combo = false;
            }
            return None;
        }
        if key.alt() && !MODIFIERS.contains(&v) {
            self.alt_combo = true;
        }
        match v {
            vk::CONVERT | vk::KANA | vk::OEM_COPY | vk::IME_ON => return Some(KeyInput::SetJapanese(true)),
            vk::NONCONVERT | vk::OEM_ATTN | vk::IME_OFF => return Some(KeyInput::SetJapanese(false)),
            vk::KANJI | vk::OEM_AUTO | vk::OEM_ENLW => return Some(KeyInput::ToggleJapanese),
            _ => {}
        }
        if v == vk::F13 && self.has(WinToggle::F13) {
            return Some(KeyInput::ToggleJapanese);
        }
        if v == vk::SPACE && key.ctrl() && !key.alt() && !key.win() && self.has(WinToggle::CtrlSpace) {
            return Some(KeyInput::ToggleJapanese);
        }
        if MODIFIERS.contains(&v) {
            return None;
        }
        // PC: Ctrl+U/I/O/P/T は F6〜F10 と同じ。MAC: Ctrl+J/K/L/; は macOS の日本語入力と同じ。
        // どちらも未確定がなければエンジンがアプリへ渡す
        if key.ctrl() && !key.alt() && !key.win() {
            if let Some(w) = self.width_key(key) {
                return Some(KeyInput::ConvertWidth(w));
            }
        }
        // Ctrl・Alt・Win と一緒に押されたキーはショートカットとしてアプリへ渡す
        if key.ctrl() || key.alt() || key.win() {
            return Some(KeyInput::Other);
        }
        let shift = key.shift();
        Some(match v {
            vk::BACK => KeyInput::Backspace,
            vk::RETURN => KeyInput::Enter,
            vk::SPACE => if shift { KeyInput::ShiftSpace } else { KeyInput::Space },
            vk::UP => if shift { KeyInput::Other } else { KeyInput::Up },
            vk::DOWN => if shift { KeyInput::Other } else { KeyInput::Down },
            vk::LEFT => if shift { KeyInput::ShiftLeft } else { KeyInput::Left },
            vk::RIGHT => if shift { KeyInput::ShiftRight } else { KeyInput::Right },
            vk::ESCAPE => KeyInput::Escape,
            vk::HOME => if shift { KeyInput::Other } else { KeyInput::Home },
            vk::END => if shift { KeyInput::Other } else { KeyInput::End },
            vk::DELETE => KeyInput::DeleteForward,
            vk::F6 => KeyInput::ConvertWidth(WidthTarget::Hiragana),
            vk::F7 => KeyInput::ConvertWidth(WidthTarget::Katakana),
            vk::F8 => KeyInput::ConvertWidth(WidthTarget::HalfKatakana),
            vk::F9 => KeyInput::ConvertWidth(WidthTarget::FullAlnum),
            vk::F10 => KeyInput::ConvertWidth(WidthTarget::HalfAlnum),
            _ => {
                if key.char >= 0x20 && key.char != 0x7F && key.char < 0x10000 {
                    KeyInput::Text(key.char as u16)
                } else {
                    KeyInput::Other
                }
            }
        })
    }

    fn width_key(&self, key: &WinKey) -> Option<WidthTarget> {
        let v = key.vk;
        match self.key_style {
            KeyStyle::Pc => {
                if key.shift() {
                    return None;
                }
                match v {
                    0x55 => Some(WidthTarget::Hiragana),     // U
                    0x49 => Some(WidthTarget::Katakana),     // I
                    0x4F => Some(WidthTarget::HalfKatakana), // O
                    0x50 => Some(WidthTarget::FullAlnum),    // P
                    0x54 => Some(WidthTarget::HalfAlnum),    // T
                    _ => None,
                }
            }
            KeyStyle::Mac => {
                // ; と : は配列で場所が違うので、文字（Mac・Linux が送る）で見る。文字が無ければ（Windows）仮想キーで見る
                if key.char == ';' as i32 || key.char == ':' as i32 {
                    return Some(WidthTarget::HalfAlnum);
                }
                if key.char == 0 && (v == vk::OEM_1 || v == vk::OEM_PLUS) {
                    return Some(WidthTarget::HalfAlnum);
                }
                if key.shift() {
                    return None;
                }
                match v {
                    0x4A => Some(WidthTarget::Hiragana),  // J
                    0x4B => Some(WidthTarget::Katakana),  // K
                    0x4C => Some(WidthTarget::FullAlnum), // L
                    _ => None,
                }
            }
        }
    }

    /// OnTestKeyUp 用: [`on_key_up`](Self::on_key_up) で切り替えになるか（状態は変えない）
    pub fn on_key_up_would_toggle(&self, key: &WinKey) -> bool {
        key.vk == vk::RMENU && !self.alt_combo && self.has(WinToggle::RightAltTap)
    }

    /// 右 Alt の単押しが成立したら切り替えを返す
    pub fn on_key_up(&mut self, key: &WinKey) -> Option<KeyInput> {
        if key.vk != vk::RMENU {
            return None;
        }
        let toggle = self.on_key_up_would_toggle(key);
        self.alt_combo = false;
        toggle.then_some(KeyInput::ToggleJapanese)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(vk: i32, char: i32, mods: i32) -> WinKey {
        WinKey { down: true, vk, char, mods, repeat: false }
    }

    #[test]
    fn right_alt_tap_toggles_only_without_combo() {
        let mut m = WinKeyMapper::new();
        assert_eq!(m.on_key_down(&k(vk::RMENU, 0, 0)), None);
        assert_eq!(m.on_key_up(&k(vk::RMENU, 0, 0)), Some(KeyInput::ToggleJapanese));
        m.on_key_down(&k(vk::RMENU, 0, 0));
        assert_eq!(m.on_key_down(&k(0x41, 'a' as i32, Mods::ALT)), Some(KeyInput::Other));
        assert!(!m.on_key_up_would_toggle(&k(vk::RMENU, 0, 0)));
        assert_eq!(m.on_key_up(&k(vk::RMENU, 0, 0)), None);
    }

    #[test]
    fn ctrl_widths_follow_style() {
        let mut m = WinKeyMapper::new();
        assert_eq!(m.on_key_down(&k(0x55, 'u' as i32, Mods::CTRL)), Some(KeyInput::ConvertWidth(WidthTarget::Hiragana)));
        assert_eq!(m.on_key_down(&k(0x4A, 'j' as i32, Mods::CTRL)), Some(KeyInput::Other));
        m.key_style = KeyStyle::Mac;
        assert_eq!(m.on_key_down(&k(0x4A, 'j' as i32, Mods::CTRL)), Some(KeyInput::ConvertWidth(WidthTarget::Hiragana)));
        assert_eq!(m.on_key_down(&k(vk::OEM_1, 0, Mods::CTRL)), Some(KeyInput::ConvertWidth(WidthTarget::HalfAlnum)));
    }

    #[test]
    fn plain_text_and_controls() {
        let mut m = WinKeyMapper::new();
        assert_eq!(m.on_key_down(&k(0x41, 'a' as i32, 0)), Some(KeyInput::Text('a' as u16)));
        assert_eq!(m.on_key_down(&k(0x41, 0x7F, 0)), Some(KeyInput::Other));
        assert_eq!(m.on_key_down(&k(0x41, 0x1F600, 0)), Some(KeyInput::Other));
        assert_eq!(m.on_key_down(&k(vk::SHIFT, 0, Mods::SHIFT)), None);
        assert_eq!(m.on_key_down(&k(vk::SPACE, 0x20, Mods::CTRL)), Some(KeyInput::ToggleJapanese));
        m.triggers.clear();
        assert_eq!(m.on_key_down(&k(vk::SPACE, 0x20, Mods::CTRL)), Some(KeyInput::Other));
    }
}
