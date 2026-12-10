//! 設定（Kotlin の `DesktopSettings` と `DesktopStore.loadSettings`・`saveSettings`）。項目名は Android 版の `KanadeSettings` と同じ

use crate::properties;
use kanade_dict::user::is_kotlin_whitespace;
use kanade_engine::EngineSettings;
use kanade_host::state::DEFAULT_LIMITED_APPS;
use kanade_host::winkey::{KeyStyle, WinToggle};
use kanade_text::u16s;
use std::collections::HashMap;

pub const KEY_TRIGGERS: &str = "toggle_triggers";
pub const KEY_KEY_STYLE: &str = "key_style";
pub const KEY_FULL_WIDTH: &str = "full_width_symbols";
pub const KEY_LIVE: &str = "live_conversion";
pub const KEY_PUNCTUATION: &str = "punctuation";
pub const KEY_PAIR_BRACKETS: &str = "pair_brackets";
pub const KEY_EMOJI: &str = "emoji_shortcodes";
pub const KEY_EMOJI_PREFIX: &str = "emoji_prefix";
pub const KEY_EMOJI_TWICE: &str = "emoji_prefix_twice";
pub const KEY_ZENZ_MODE: &str = "zenz_mode";
pub const KEY_START_MODE: &str = "start_mode";
pub const KEY_APP_RULES: &str = "app_rules";
pub const KEY_MAC_SWITCH_KEYS: &str = "mac_switch_keys";
pub const KEY_REMOTE_APPS: &str = "remote_apps";
pub const KEY_SPOKEN_PUNCT: &str = "spoken_punctuation";
pub const KEY_VOICE_SOUNDS: &str = "voice_sounds";
pub const KEY_VOICE_COMMANDS: &str = "voice_commands";
pub const KEY_CONTINUOUS_IDLE: &str = "continuous_idle_seconds";
pub const KEY_LEARNING: &str = "learning";
pub const KEY_LAST_MODE: &str = "last_japanese";
pub const KEY_VOICE_FINAL: &str = "voice_final";
pub const KEY_UI_LANGUAGE: &str = "ui_language";
pub const KEY_VOICE_FINAL_EN: &str = "voice_final_en";
pub const KEY_VOICE_HOLD: &str = "voice_hold_keys";
pub const KEY_VOICE_TOGGLE: &str = "voice_toggle_key";
pub const KEY_INPUT_LOG: &str = "input_log";
pub const KEY_INPUT_LOG_DAYS: &str = "input_log_days";
pub const KEY_INPUT_LOG_MAX_MB: &str = "input_log_max_mb";
pub const KEY_INPUT_LOG_LIMITED: &str = "input_log_limited_apps";

pub const ZENZ_MODES: [&str; 2] = ["CORRECT", "RERANK"];
pub const START_MODES: [&str; 3] = ["LAST", "JAPANESE", "ENGLISH"];
pub const MAC_SWITCH_KEYS: [&str; 2] = ["KANADE", "MACOS"];
/// 聞き続けるモードの、話さなければ終える秒数の選択肢（Android 版と同じ。0 は終えない）
pub const CONTINUOUS_IDLES: [i32; 4] = [0, 30, 60, 120];
pub const UI_LANGUAGES: [&str; 3] = ["auto", "ja", "en"];

/// 確定の文を作る音声認識のモデル（Kotlin の `VoiceFinal`。id・英語に使えるか）
pub const VOICE_FINALS: [(&str, bool); 7] = [
    ("parakeet", false),
    ("reazon", false),
    ("sensevoice", false),
    ("whisper-small", true),
    ("whisper-kotoba", false),
    ("whisper-turbo", true),
    ("parakeet-en", true),
];

/// 一致試験だけが使う、既定の差し替え（[`override_default_voice_final`]）
static DEFAULT_VOICE_FINAL_OVERRIDE: std::sync::RwLock<Option<&'static str>> = std::sync::RwLock::new(None);

/// 一致試験用: 既定の確定のモデルを差し替える（Kotlin の見本 testdata/settings は Linux で録ったので、その既定 parakeet で比べる）。
/// None で元に戻す。本番では呼ばない
#[doc(hidden)]
pub fn override_default_voice_final(id: Option<&'static str>) {
    *DEFAULT_VOICE_FINAL_OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = id;
}

/// 一致試験用: 既定のキーの流儀を差し替える（見本は Linux で録ったので、macOS でも PC で比べる）。本番では呼ばない
static DEFAULT_KEY_STYLE_OVERRIDE: std::sync::RwLock<Option<KeyStyle>> = std::sync::RwLock::new(None);

#[doc(hidden)]
pub fn override_default_key_style(style: Option<KeyStyle>) {
    *DEFAULT_KEY_STYLE_OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = style;
}

fn default_key_style() -> KeyStyle {
    DEFAULT_KEY_STYLE_OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(KeyStyle::default_for_os)
}

/// 既定: Windows は whisper-small、ほかは parakeet（`VoiceFinal.DEFAULT`。SPEC 8-8・10-3）
pub fn default_voice_final() -> &'static str {
    if let Some(id) = *DEFAULT_VOICE_FINAL_OVERRIDE.read().unwrap_or_else(|e| e.into_inner()) {
        return id;
    }
    if cfg!(windows) {
        "whisper-small"
    } else {
        "parakeet"
    }
}

pub const DEFAULT_VOICE_FINAL_EN: &str = "parakeet-en";

fn is_voice_final(id: &str) -> bool {
    VOICE_FINALS.iter().any(|(i, _)| *i == id)
}

fn is_voice_final_en(id: &str) -> bool {
    VOICE_FINALS.iter().any(|(i, en)| *i == id && *en)
}

/// 入り口の文字として使える 1 文字（UTF-16 で 1 単位）なら、その文字
pub fn emoji_prefix_or_null(s: &str) -> Option<String> {
    let u: Vec<u16> = s.encode_utf16().collect();
    (u.len() == 1 && EngineSettings::is_emoji_prefix(u[0])).then(|| s.to_string())
}

/// キーの名前の並びをそろえる（空白を除く。fcitx5 のキーの名前に使わない文字は捨てる）
pub fn key_list(value: &str) -> String {
    value
        .split(',')
        .map(|k| k.trim_matches(is_kotlin_whitespace).chars().filter(|c| c.is_alphanumeric() || *c == '+' || *c == '_').collect::<String>())
        .filter(|k| !k.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopSettings {
    pub full_width_symbols: bool,
    pub live_conversion: bool,
    pub punctuation: String,
    pub pair_brackets: bool,
    pub emoji_shortcodes: bool,
    pub emoji_prefix: String,
    pub emoji_prefix_twice: bool,
    pub zenz_mode: String,
    pub start_mode: String,
    /// アプリごとの打ち始め（SPEC 2-6。Rust のエンジンはまだ使わず、読み書きだけする）
    pub app_rules: String,
    pub mac_switch_keys: String,
    pub remote_apps: String,
    /// 重複なし。保存は並びのまま、比べるときも並びを見る（Kotlin の `Set` は並びを見ない。読み込みの順は設定のファイルの順）
    pub toggles: Vec<WinToggle>,
    pub key_style: KeyStyle,
    pub spoken_punctuation: bool,
    pub voice_sounds: bool,
    pub voice_commands: bool,
    pub continuous_idle_seconds: i32,
    pub learning: bool,
    pub last_japanese: bool,
    pub voice_final: String,
    pub ui_language: String,
    pub voice_final_en: String,
    pub voice_hold_keys: String,
    pub voice_toggle_key: String,
    pub input_log: bool,
    pub input_log_days: i32,
    pub input_log_max_mb: i32,
    pub input_log_limited_apps: String,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        DesktopSettings {
            full_width_symbols: true,
            live_conversion: true,
            punctuation: "、。".into(),
            pair_brackets: true,
            emoji_shortcodes: true,
            emoji_prefix: ":".into(),
            emoji_prefix_twice: false,
            zenz_mode: "CORRECT".into(),
            start_mode: "LAST".into(),
            app_rules: String::new(),
            mac_switch_keys: "KANADE".into(),
            remote_apps: String::new(),
            toggles: WinToggle::ALL.to_vec(),
            key_style: default_key_style(),
            spoken_punctuation: true,
            voice_sounds: true,
            voice_commands: true,
            continuous_idle_seconds: 60,
            learning: true,
            last_japanese: false,
            voice_final: default_voice_final().into(),
            ui_language: "auto".into(),
            voice_final_en: DEFAULT_VOICE_FINAL_EN.into(),
            voice_hold_keys: "F12,Alt_R".into(),
            voice_toggle_key: "Control+Alt+space".into(),
            input_log: false,
            input_log_days: 90,
            input_log_max_mb: 200,
            input_log_limited_apps: DEFAULT_LIMITED_APPS.into(),
        }
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// 名前の列を並びのまま重複なしで（Kotlin の `LinkedHashSet`）
fn dedup(v: impl IntoIterator<Item = WinToggle>) -> Vec<WinToggle> {
    let mut out = Vec::new();
    for t in v {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

impl DesktopSettings {
    pub fn engine_settings(&self) -> EngineSettings {
        EngineSettings {
            full_width_symbols: self.full_width_symbols,
            live_conversion: self.live_conversion,
            punctuation: u16s(&self.punctuation),
            pair_brackets: self.pair_brackets,
            emoji_shortcodes: self.emoji_shortcodes,
            emoji_prefix: self.emoji_prefix.encode_utf16().next().unwrap_or(b':' as u16),
            emoji_prefix_twice: self.emoji_prefix_twice,
            ..EngineSettings::default()
        }
    }

    /// 設定のファイルの中身から読む（足りない・おかしい項目は既定のまま）。`\u` の形が壊れていれば `Err`
    pub fn parse(text: &str) -> Result<DesktopSettings, String> {
        let p = properties::load(text)?;
        Ok(Self::from_properties(&p))
    }

    pub fn from_properties(p: &HashMap<String, String>) -> DesktopSettings {
        let d = DesktopSettings::default();
        let get = |k: &str| p.get(k).map(|v| v.trim_matches(is_kotlin_whitespace));
        let boolean = |k: &str, default: bool| match get(k) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        };
        let int_in = |k: &str, ok: &dyn Fn(i32) -> bool, default: i32| get(k).and_then(|v| v.parse::<i32>().ok()).filter(|v| ok(*v)).unwrap_or(default);
        let upper_in = |k: &str, set: &[&str], default: &str| get(k).map(str::to_uppercase).filter(|v| set.contains(&v.as_str())).unwrap_or_else(|| default.to_string());
        DesktopSettings {
            full_width_symbols: boolean(KEY_FULL_WIDTH, d.full_width_symbols),
            live_conversion: boolean(KEY_LIVE, d.live_conversion),
            punctuation: get(KEY_PUNCTUATION).filter(|v| utf16_len(v) == 2).map_or(d.punctuation, str::to_string),
            pair_brackets: boolean(KEY_PAIR_BRACKETS, d.pair_brackets),
            emoji_shortcodes: boolean(KEY_EMOJI, d.emoji_shortcodes),
            emoji_prefix: get(KEY_EMOJI_PREFIX).and_then(emoji_prefix_or_null).unwrap_or(d.emoji_prefix),
            emoji_prefix_twice: boolean(KEY_EMOJI_TWICE, d.emoji_prefix_twice),
            zenz_mode: upper_in(KEY_ZENZ_MODE, &ZENZ_MODES, &d.zenz_mode),
            start_mode: upper_in(KEY_START_MODE, &START_MODES, &d.start_mode),
            app_rules: get(KEY_APP_RULES).map_or(d.app_rules, str::to_string),
            remote_apps: get(KEY_REMOTE_APPS).map_or(d.remote_apps, str::to_string),
            mac_switch_keys: upper_in(KEY_MAC_SWITCH_KEYS, &MAC_SWITCH_KEYS, &d.mac_switch_keys),
            toggles: match p.get(KEY_TRIGGERS) {
                // 名前は trim するが、知らない名前は捨てる。キーがあれば空でも空（Kotlin と同じ）
                Some(v) => dedup(v.split(',').filter_map(|n| WinToggle::parse(n.trim_matches(is_kotlin_whitespace)))),
                None => d.toggles,
            },
            key_style: get(KEY_KEY_STYLE).map(str::to_uppercase).and_then(|v| KeyStyle::parse(&v)).unwrap_or(d.key_style),
            spoken_punctuation: boolean(KEY_SPOKEN_PUNCT, d.spoken_punctuation),
            voice_sounds: boolean(KEY_VOICE_SOUNDS, d.voice_sounds),
            voice_commands: boolean(KEY_VOICE_COMMANDS, d.voice_commands),
            continuous_idle_seconds: int_in(KEY_CONTINUOUS_IDLE, &|v| CONTINUOUS_IDLES.contains(&v), d.continuous_idle_seconds),
            learning: boolean(KEY_LEARNING, d.learning),
            last_japanese: boolean(KEY_LAST_MODE, d.last_japanese),
            voice_final: get(KEY_VOICE_FINAL).filter(|v| is_voice_final(v)).map_or(d.voice_final, str::to_string),
            ui_language: get(KEY_UI_LANGUAGE).filter(|v| UI_LANGUAGES.contains(v)).map_or(d.ui_language, str::to_string),
            voice_final_en: get(KEY_VOICE_FINAL_EN).filter(|v| is_voice_final_en(v)).map_or(d.voice_final_en, str::to_string),
            voice_hold_keys: p.get(KEY_VOICE_HOLD).map_or(d.voice_hold_keys, |v| key_list(v)),
            voice_toggle_key: p.get(KEY_VOICE_TOGGLE).map_or(d.voice_toggle_key, |v| key_list(v)),
            input_log: boolean(KEY_INPUT_LOG, d.input_log),
            input_log_days: int_in(KEY_INPUT_LOG_DAYS, &|v| (1..=3650).contains(&v), d.input_log_days),
            input_log_max_mb: int_in(KEY_INPUT_LOG_MAX_MB, &|v| (1..=100_000).contains(&v), d.input_log_max_mb),
            input_log_limited_apps: get(KEY_INPUT_LOG_LIMITED).map_or(d.input_log_limited_apps, str::to_string),
        }
    }

    /// 保存するファイルの中身（コメント付き。Kotlin の `saveSettings` と同じ文面）
    pub fn to_properties_text(&self) -> String {
        let s = self;
        let mut o = String::new();
        let mut line = |t: String| {
            o.push_str(&t);
            o.push('\n');
        };
        line("# Kanade（Windows 版）の設定。保存するとすぐ反映されます".into());
        line("# 日本語入力中の数字・記号・大文字を全角にする".into());
        line(format!("{KEY_FULL_WIDTH}={}", s.full_width_symbols));
        line("# 打鍵ごとに変換結果を出す（ライブ変換）".into());
        line(format!("{KEY_LIVE}={}", s.live_conversion));
        line("# 句読点（、。 ，． 、． ，。 のどれか）".into());
        line(format!("{KEY_PUNCTUATION}={}", s.punctuation));
        line("# 開き括弧を打ったら閉じ括弧も入れ、カーソルを中に置く".into());
        line(format!("{KEY_PAIR_BRACKETS}={}", s.pair_brackets));
        line("# : に続けて絵文字の名前を打つと絵文字を候補に出す（:rocket → 🚀）".into());
        line(format!("{KEY_EMOJI}={}", s.emoji_shortcodes));
        line("# 絵文字の名前の入り口の文字（: ; / @ ! など、記号1文字）".into());
        line(format!("{KEY_EMOJI_PREFIX}={}", s.emoji_prefix));
        line("# 入り口の文字を2回続けて打ったときだけ絵文字の名前にする（::rocket）".into());
        line(format!("{KEY_EMOJI_TWICE}={}", s.emoji_prefix_twice));
        line("# zenz の使い方（CORRECT は1位を確かめて直す・軽い、RERANK は候補を全部並べ替える・打つたびに重い）".into());
        line(format!("{KEY_ZENZ_MODE}={}", s.zenz_mode));
        line(format!("{KEY_START_MODE}={}", s.start_mode));
        line("# アプリごとの打ち始め（設定の画面で変える）".into());
        line(format!("{KEY_APP_RULES}={}", s.app_rules));
        line(format!("{KEY_MAC_SWITCH_KEYS}={}", s.mac_switch_keys));
        line(format!("{KEY_REMOTE_APPS}={}", s.remote_apps));
        line("# 日本語のオン/オフに使うキー（RIGHT_ALT_TAP・CTRL_SPACE・F13 をカンマ区切りで。変換/無変換・半角/全角はいつでも使える）".into());
        line(format!("{KEY_TRIGGERS}={}", s.toggles.iter().map(|t| t.name()).collect::<Vec<_>>().join(",")));
        line("# 入力中の Ctrl のキー（PC は Ctrl+U/I/O/P/T でひらがな・カタカナ・半角カナ・全角英数・半角英数、MAC は macOS と同じ Ctrl+J/K/L/; でひらがな・カタカナ・全角英字・半角英字。F6〜F10 はどちらでも使える）".into());
        line(format!("{KEY_KEY_STYLE}={}", s.key_style.name()));
        line("# 音声入力で「まる」「てん」などを句読点にする".into());
        line(format!("{KEY_SPOKEN_PUNCT}={}", s.spoken_punctuation));
        line("# 録音を始めた・終えたときに効果音を鳴らす".into());
        line(format!("{KEY_VOICE_SOUNDS}={}", s.voice_sounds));
        line("# 声のコマンド（送って・次へ・全部消して・止めて・取り消して）を受け取る".into());
        line(format!("{KEY_VOICE_COMMANDS}={}", s.voice_commands));
        line("# 聞き続けるモード（録音キーを短く押す）で、これだけ話さなければ終える秒数（30・60・120。0 なら終えない）".into());
        line(format!("{KEY_CONTINUOUS_IDLE}={}", s.continuous_idle_seconds));
        line("# 音声入力の確定の文を作るモデル（parakeet・reazon・sensevoice・whisper-small・whisper-kotoba・whisper-turbo）".into());
        line(format!("{KEY_VOICE_FINAL}={}", s.voice_final));
        line("# 選んだ変換を覚えて次から先に出す".into());
        line(format!("{KEY_LEARNING}={}", s.learning));
        line("# 画面に出す文字の言語（auto は Windows の表示言語に合わせる・ja・en）".into());
        line(format!("{KEY_UI_LANGUAGE}={}", s.ui_language));
        line("# Linux 版: 英語の口述のモデル（Kanade 以外の入力方式で録音キーを押したとき。parakeet-en・whisper-small・whisper-turbo）".into());
        line(format!("{KEY_VOICE_FINAL_EN}={}", s.voice_final_en));
        line("# Linux 版: どの入力方式でも、押している間だけ録音するキー（fcitx5 のキーの名前をカンマ区切り。例 F12,Alt_R,F9）".into());
        line(format!("{KEY_VOICE_HOLD}={}", s.voice_hold_keys));
        line("# Linux 版: 押すたびに録音を始める・終えるキー（例 Control+Alt+space。空なら使わない）。録音中の Esc で取り消す".into());
        line(format!("{KEY_VOICE_TOGGLE}={}", s.voice_toggle_key));
        line("# 入力の記録（確定・取り消し・日英の切り替え・音声入力などを、この端末の input-log/ に日ごとのファイルで残す。外へは送らない。パスワード欄は残さない）".into());
        line(format!("{KEY_INPUT_LOG}={}", s.input_log));
        line("# 入力の記録を残す日数と、合計の容量の上限（MB）。超えた分は古い日から消す".into());
        line(format!("{KEY_INPUT_LOG_DAYS}={}", s.input_log_days));
        line(format!("{KEY_INPUT_LOG_MAX_MB}={}", s.input_log_max_mb));
        line("# 入力の記録で、確定と日英の切り替えだけ残すアプリ（名前に含まれていれば当たる。カンマ区切り）".into());
        line(format!("{KEY_INPUT_LOG_LIMITED}={}", s.input_log_limited_apps));
        line("# 前回の日本語のオン/オフ（エンジンが書く）".into());
        line(format!("{KEY_LAST_MODE}={}", s.last_japanese));
        o
    }

    /// 見本の比べ用: 全項目を `名前\t値` の行にしたもの（Kotlin の試験が同じ形を書く）
    pub fn dump(&self) -> String {
        let s = self;
        let mut toggles: Vec<&str> = s.toggles.iter().map(|t| t.name()).collect();
        toggles.sort();
        [
            (KEY_FULL_WIDTH, s.full_width_symbols.to_string()),
            (KEY_LIVE, s.live_conversion.to_string()),
            (KEY_PUNCTUATION, s.punctuation.clone()),
            (KEY_PAIR_BRACKETS, s.pair_brackets.to_string()),
            (KEY_EMOJI, s.emoji_shortcodes.to_string()),
            (KEY_EMOJI_PREFIX, s.emoji_prefix.clone()),
            (KEY_EMOJI_TWICE, s.emoji_prefix_twice.to_string()),
            (KEY_ZENZ_MODE, s.zenz_mode.clone()),
            (KEY_START_MODE, s.start_mode.clone()),
            (KEY_MAC_SWITCH_KEYS, s.mac_switch_keys.clone()),
            (KEY_REMOTE_APPS, s.remote_apps.clone()),
            (KEY_TRIGGERS, toggles.join(",")),
            (KEY_KEY_STYLE, s.key_style.name().to_string()),
            (KEY_SPOKEN_PUNCT, s.spoken_punctuation.to_string()),
            (KEY_VOICE_SOUNDS, s.voice_sounds.to_string()),
            (KEY_VOICE_COMMANDS, s.voice_commands.to_string()),
            (KEY_CONTINUOUS_IDLE, s.continuous_idle_seconds.to_string()),
            (KEY_LEARNING, s.learning.to_string()),
            (KEY_LAST_MODE, s.last_japanese.to_string()),
            (KEY_VOICE_FINAL, s.voice_final.clone()),
            (KEY_UI_LANGUAGE, s.ui_language.clone()),
            (KEY_VOICE_FINAL_EN, s.voice_final_en.clone()),
            (KEY_VOICE_HOLD, s.voice_hold_keys.clone()),
            (KEY_VOICE_TOGGLE, s.voice_toggle_key.clone()),
            (KEY_INPUT_LOG, s.input_log.to_string()),
            (KEY_INPUT_LOG_DAYS, s.input_log_days.to_string()),
            (KEY_INPUT_LOG_MAX_MB, s.input_log_max_mb.to_string()),
            (KEY_INPUT_LOG_LIMITED, s.input_log_limited_apps.clone()),
        ]
        .iter()
        .map(|(k, v)| format!("{k}\t{v}\n"))
        .collect()
    }
}

pub(crate) fn dedup_toggles(v: impl IntoIterator<Item = WinToggle>) -> Vec<WinToggle> {
    dedup(v)
}

#[cfg(test)]
mod default_tests {
    /// OS ごとの既定（SPEC 8-8・10-3）。一致試験（tests/golden.rs）は既定を parakeet に差し替えて比べるので、ここで確かめる
    #[test]
    fn default_voice_final_depends_on_os() {
        assert_eq!(super::default_voice_final(), if cfg!(windows) { "whisper-small" } else { "parakeet" });
    }
}
