//! 入力の記録（Kotlin の `InputEngine` の「入力の記録」の節。docs/INPUT-LOG.md）。
//!
//! 出来事は [`ImeCommand`] に混ぜず、エンジンの中の受け箱に積んで [`Engine::drain_events`] で取り出す。
//! 時刻はエンジンが持たず、呼び出しの `now_ms` を使う（Kotlin の `clock()`）。
//! 受け箱を使わない（[`Engine::set_recording`] が false）か、入力欄が [`FieldKind::Normal`]・[`FieldKind::Plain`] でなければ何も積まない。
//! 日本語オフで打った語（`direct`）は [`FieldKind::Normal`] だけ

use crate::engine::{take_last, Engine, Phase};
use crate::types::*;
use kanade_dict::user::is_kotlin_whitespace;
use kanade_text::{u16s, U16String};

/// キーの並び・英字の語の長さの上限（UTF-16 の単位）
const MAX_KEYS: usize = 256;
/// `ctx`・`before` の長さ
const CTX_LEN: usize = 32;
/// 確定の直後の Backspace を数える窓
const FIX_WINDOW_MS: i64 = 5000;
/// 1 つの一続きで溜める語の数
const MAX_DIRECT_WORDS: usize = 64;
/// `before` のために覚えておく直前の文の長さ
const RECENT_LEN: usize = 64;

/// 入力欄の種類（Kotlin の `FieldKind`）。[`FieldKind::Normal`]・[`FieldKind::Plain`] 以外では何も記録しない
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FieldKind {
    /// 秘密でないと確かめられた欄
    Normal,
    /// 秘密の印が無いだけの欄。確定・切り替え・キーの並びは書くが、日本語オフで打った語は書かない
    Plain,
    Secret,
    NoLearn,
    #[default]
    Unknown,
}

impl FieldKind {
    /// プロトコルの `field` 行の kind（知らない値は秘密の側に倒す）
    pub fn parse(s: &str) -> FieldKind {
        match s {
            "normal" => FieldKind::Normal,
            "plain" => FieldKind::Plain,
            "nolearn" => FieldKind::NoLearn,
            _ => FieldKind::Secret,
        }
    }
}

/// 今の入力欄について、記録のために知っていること（Kotlin の `LogField`）。
/// `limited` は、ターミナル・パスワード管理アプリなど（確定と切り替えだけ残し、キー・取り消し・英字の語は残さない）
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LogField {
    pub kind: FieldKind,
    pub app: String,
    pub fld: String,
    pub limited: bool,
}

/// 出来事の欄の値（JSON にする前の形）
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogValue {
    Str(U16String),
    Int(i64),
    Bool(bool),
    /// エンジンは出さない（JSON の書き出しの試験用。Kotlin の `JsonLine` が null を書くので）
    Null,
    List(Vec<LogValue>),
    Map(Vec<(&'static str, LogValue)>),
}

impl From<&str> for LogValue {
    fn from(s: &str) -> Self {
        LogValue::Str(u16s(s))
    }
}

impl From<U16String> for LogValue {
    fn from(s: U16String) -> Self {
        LogValue::Str(s)
    }
}

impl From<i64> for LogValue {
    fn from(n: i64) -> Self {
        LogValue::Int(n)
    }
}

impl From<bool> for LogValue {
    fn from(b: bool) -> Self {
        LogValue::Bool(b)
    }
}

/// 入力の記録の 1 件（Kotlin の `InputEvent`）。`fields` は出す順（`seq`・`app`・`src`・`fld` が先頭）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputEvent {
    pub t: i64,
    pub ev: &'static str,
    pub fields: Vec<(&'static str, LogValue)>,
}

impl InputEvent {
    pub fn get(&self, key: &str) -> Option<&LogValue> {
        self.fields.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
}

type Fields = Vec<(&'static str, LogValue)>;

/// 記録の状態（Kotlin の `log*`・`direct*`・`fix*` の欄）
pub(crate) struct LogState {
    /// 受け箱を使うか（Kotlin の `recorder != null`）
    pub recording: bool,
    pub events: Vec<InputEvent>,
    /// 最後に渡された時刻（Kotlin の `clock()`）
    pub now: i64,
    pub resize: i64,
    pub field: LogField,
    pub source: String,
    pub by: String,
    seq: i64,
    keys: U16String,
    last_token: U16String,
    carry: U16String,
    start: i64,
    /// この入力欄で直前に入れた文（`switch` の `before`）
    recent: U16String,
    direct_word: U16String,
    direct_run: U16String,
    direct_words: Vec<(U16String, &'static str)>,
    fix_ref: i64,
    fix_commit_t: i64,
    fix_last_t: i64,
    fix_bs: i64,
}

impl Default for LogState {
    fn default() -> Self {
        LogState {
            recording: false,
            events: Vec::new(),
            now: 0,
            resize: 0,
            field: LogField::default(),
            source: "hw".into(),
            by: "key".into(),
            seq: 0,
            keys: Vec::new(),
            last_token: Vec::new(),
            carry: Vec::new(),
            start: 0,
            recent: Vec::new(),
            direct_word: Vec::new(),
            direct_run: Vec::new(),
            direct_words: Vec::new(),
            fix_ref: -1,
            fix_commit_t: 0,
            fix_last_t: 0,
            fix_bs: 0,
        }
    }
}

/// Kotlin の `Char.isLetterOrDigit()`。ASCII は同じ。ASCII の外は Rust の `is_alphanumeric` で近似する
/// （Java は字の種類 L*・Nd だけ。Rust は Nl・No・一部の結合文字も含む。違いは docs/RUST-PHASE2.md）
fn is_letter_or_digit(c: u16) -> bool {
    if c < 0x80 {
        return (c as u8).is_ascii_alphanumeric();
    }
    char::from_u32(c as u32).is_some_and(|ch| ch.is_alphanumeric())
}

fn is_ws(c: u16) -> bool {
    char::from_u32(c as u32).is_some_and(is_kotlin_whitespace)
}

const SECRET_PREFIXES: [&str; 10] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "xox",
    "akia",
    "asia",
    "glpat-",
    "eyj",
    "bearer",
];

/// 直接入力の語が秘密の鍵に見えるか（Kotlin の `FieldKind.looksLikeSecret`）
pub fn looks_like_secret(word: &[u16]) -> bool {
    if word.iter().any(|&c| is_ws(c)) {
        return false;
    }
    let lower = String::from_utf16_lossy(word).to_lowercase();
    if SECRET_PREFIXES.iter().any(|p| lower.starts_with(p)) && word.len() >= 8 {
        return true;
    }
    if word.len() < 8 {
        return false;
    }
    let has = |f: &dyn Fn(u16) -> bool| word.iter().any(|&c| f(c));
    let kinds = [
        has(&|c| (b'a' as u16..=b'z' as u16).contains(&c)),
        has(&|c| (b'A' as u16..=b'Z' as u16).contains(&c)),
        has(&|c| (b'0' as u16..=b'9' as u16).contains(&c)),
        has(&|c| (0x21..=0x7e).contains(&c) && !is_letter_or_digit(c)),
    ]
    .iter()
    .filter(|&&b| b)
    .count();
    kinds >= 3
}

fn key_token(input: &KeyInput) -> Option<U16String> {
    let s = |x: &str| Some(u16s(x));
    match input {
        KeyInput::Text(c) => {
            if *c == b'{' as u16 {
                s("{{")
            } else {
                Some(vec![*c])
            }
        }
        KeyInput::Backspace => s("{BS}"),
        KeyInput::Enter => s("{ENT}"),
        KeyInput::Space => s("{SP}"),
        KeyInput::ShiftSpace => s("{SSP}"),
        KeyInput::Escape => s("{ESC}"),
        KeyInput::Tab => s("{TAB}"),
        KeyInput::Up => s("{U}"),
        KeyInput::Down => s("{D}"),
        KeyInput::Left => s("{L}"),
        KeyInput::Right => s("{R}"),
        KeyInput::Home => s("{HOME}"),
        KeyInput::End => s("{END}"),
        KeyInput::DeleteForward => s("{DEL}"),
        KeyInput::ShiftLeft => s("{SL}"),
        KeyInput::ShiftRight => s("{SR}"),
        KeyInput::SelectCandidate(i) => s(&format!("{{#{i}}}")),
        KeyInput::ConvertWidth(t) => {
            let n = WidthTarget::ALL
                .iter()
                .position(|x| x == t)
                .expect("ALL に全部ある");
            s(&format!("{{F{}}}", 6 + n))
        }
        KeyInput::ReplaceLast { text, .. } => {
            let mut out = Vec::with_capacity(text.len());
            for &c in text {
                out.push(c);
                if c == b'{' as u16 {
                    out.push(c);
                }
            }
            Some(out)
        }
        KeyInput::Other => s("{OTH}"),
        KeyInput::SetJapanese(_) | KeyInput::ToggleJapanese => None,
    }
}

fn str_val(s: &str) -> LogValue {
    LogValue::Str(u16s(s))
}

impl Engine {
    // ---- 外から入れるもの ----

    /// 今の入力欄の種類とアプリ。違えば溜めたもの（英字の語・確定の直後の Backspace）を前の入力欄の名前で書き出す。
    /// アプリか種類が替われば「直前に入れた文」を忘れる
    pub fn set_log_field(&mut self, field: LogField, now_ms: i64) {
        self.s.log.now = now_ms;
        if field != self.s.log.field {
            self.flush_log_inner();
            if field.app != self.s.log.field.app || field.kind != self.s.log.field.kind {
                self.s.log.recent.clear();
            }
        }
        self.s.log.field = field;
    }

    pub fn log_field(&self) -> &LogField {
        &self.s.log.field
    }

    /// 入力のもと: hw・soft・flick・glide・voice
    pub fn set_log_source(&mut self, src: &str) {
        self.s.log.source = src.to_string();
    }

    /// 日本語⇔英字の切り替えのきっかけ（`switch` の `by`）
    pub fn set_log_by(&mut self, by: &str) {
        self.s.log.by = by.to_string();
    }

    /// 溜めているもの（直接入力の語・確定の直後の Backspace）を書き出す（入力欄が替わる・閉じるとき）
    pub fn flush_log(&mut self, now_ms: i64) {
        self.s.log.now = now_ms;
        self.flush_log_inner();
    }

    /// 音声入力の結果
    pub fn log_voice(&mut self, mode: &str, model: &str, text: &[u16], audio_ms: i64, now_ms: i64) {
        self.s.log.now = now_ms;
        if !self.log_active() || text.is_empty() {
            return;
        }
        self.flush_fix();
        self.emit(
            "voice",
            vec![
                ("src", str_val("voice")),
                ("mode", str_val(mode)),
                ("model", str_val(model)),
                ("text", LogValue::Str(text.to_vec())),
                ("audio_ms", LogValue::Int(audio_ms)),
            ],
        );
        self.remember_recent(text);
    }

    /// 声のコマンド（送って・次へ・全部消して・止めて・取り消して）
    pub fn log_voice_command(&mut self, cmd: &str, now_ms: i64) {
        self.s.log.now = now_ms;
        if !self.log_active() {
            return;
        }
        self.emit("voice_cmd", vec![("cmd", str_val(cmd))]);
    }

    /// 入力欄が変わったなど、直接入力の打鍵の並びが途切れたとき
    pub fn reset_direct_typed(&mut self, now_ms: i64) {
        self.s.log.now = now_ms;
        self.flush_direct_word("field");
        self.s.direct_typed.clear();
    }

    // ---- 中で使うもの ----

    /// 記録するか（Kotlin の `recording`）
    pub(crate) fn log_active(&self) -> bool {
        self.s.log.recording
            && matches!(self.s.log.field.kind, FieldKind::Normal | FieldKind::Plain)
    }

    /// 日本語オフで打った語を書くか（Kotlin の `recordingDirect`。秘密でないと確かめられた欄だけ、制限するアプリは除く）
    fn log_direct_active(&self) -> bool {
        self.log_active() && self.s.log.field.kind == FieldKind::Normal && !self.s.log.field.limited
    }

    fn emit(&mut self, ev: &'static str, fields: Fields) {
        let l = &mut self.s.log;
        if !l.recording {
            return;
        }
        l.seq += 1;
        let mut m: Fields = vec![
            ("seq", LogValue::Int(l.seq)),
            ("app", str_val(&l.field.app)),
            ("src", str_val(&l.source)),
        ];
        if !l.field.fld.is_empty() {
            m.push(("fld", str_val(&l.field.fld)));
        }
        // Kotlin の LinkedHashMap.putAll と同じく、同じ名前は元の位置で置き換える
        for (k, v) in fields {
            match m.iter_mut().find(|(x, _)| *x == k) {
                Some(slot) => slot.1 = v,
                None => m.push((k, v)),
            }
        }
        l.events.push(InputEvent {
            t: l.now,
            ev,
            fields: m,
        });
    }

    /// 1 つのキーを記録の用意に入れる（`handle` の頭で、記録するときだけ）
    pub(crate) fn log_input(&mut self, input: &KeyInput) {
        let now = self.s.log.now;
        // 確定の直後の Backspace（入力中でなければ、確定した文を消している）を数える
        if *input == KeyInput::Backspace && self.s.log.fix_ref >= 0 && !self.is_composing() {
            let l = &mut self.s.log;
            if now - l.fix_commit_t <= FIX_WINDOW_MS {
                l.fix_bs += 1;
                l.fix_last_t = now;
                return;
            }
        }
        self.flush_fix();
        if !self.s.japanese || self.s.log.field.limited {
            return;
        }
        let Some(token) = key_token(input) else {
            return;
        };
        let l = &mut self.s.log;
        if l.keys.is_empty() {
            l.start = now;
        }
        if l.keys.len() < MAX_KEYS {
            l.keys.extend_from_slice(&token);
        }
        l.last_token = token;
    }

    fn flush_fix(&mut self) {
        if self.s.log.fix_bs > 0 {
            let l = &self.s.log;
            let f = vec![
                ("ref", LogValue::Int(l.fix_ref)),
                ("bs", LogValue::Int(l.fix_bs)),
                ("ms", LogValue::Int(l.fix_last_t - l.fix_commit_t)),
            ];
            self.emit("fix", f);
        }
        self.s.log.fix_ref = -1;
        self.s.log.fix_bs = 0;
    }

    fn flush_log_inner(&mut self) {
        if !self.s.log.recording {
            return;
        }
        self.flush_direct_word("flush");
        self.flush_fix();
    }

    /// 入力 1 回分の記録の用意を捨てる（打った文字で確定したときは、その文字を次へ持ち越す）
    pub(crate) fn clear_log_input(&mut self) {
        let l = &mut self.s.log;
        l.keys.clear();
        l.start = 0;
        l.resize = 0;
        self.c.zenz_top = None;
        if !l.carry.is_empty() {
            l.keys = std::mem::take(&mut l.carry);
            l.start = l.now;
        }
    }

    fn remember_recent(&mut self, text: &[u16]) {
        let r = &mut self.s.log.recent;
        r.extend_from_slice(text);
        if r.len() > RECENT_LEN {
            let n = r.len() - RECENT_LEN;
            r.drain(..n);
        }
    }

    /// 日本語を確定した出来事。`live_conv` はライブ変換の文節（変換中なら None で、いまの文節を使う）。
    /// 入力中の状態を捨てる前に呼ぶ
    pub(crate) fn log_commit(
        &mut self,
        text: &[u16],
        how: &str,
        reading: &[u16],
        live_conv: Option<&Conversion>,
    ) {
        if !self.log_active() || text.is_empty() {
            return;
        }
        let limited = self.s.log.field.limited;
        let mut keys = self.s.log.keys.clone();
        if matches!(how, "typing" | "other" | "mode") && keys.ends_with(&self.s.log.last_token) {
            keys.truncate(keys.len() - self.s.log.last_token.len());
        }
        if how == "typing" {
            self.s.log.carry = self.s.log.last_token.clone();
        }
        let mut f: Fields = vec![
            ("how", str_val(how)),
            ("text", LogValue::Str(text.to_vec())),
        ];
        if !reading.is_empty() {
            f.push(("reading", LogValue::Str(reading.to_vec())));
        }
        if !limited && !keys.is_empty() {
            f.push(("keys", LogValue::Str(keys)));
        }
        f.push((
            "ctx",
            LogValue::Str(take_last(self.s.left_context.clone(), CTX_LEN)),
        ));
        let converting = match &self.phase {
            Phase::Converting(cv) => Some(cv),
            _ => None,
        };
        f.push(("conv", LogValue::Bool(converting.is_some())));
        let seg = |r: &[u16], s: &[u16], i: i64, moved: bool| {
            LogValue::Map(vec![
                ("r", LogValue::Str(r.to_vec())),
                ("s", LogValue::Str(s.to_vec())),
                ("i", LogValue::Int(i)),
                ("moved", LogValue::Bool(moved)),
            ])
        };
        let list: Option<Vec<LogValue>> = match (converting, live_conv) {
            (Some(cv), _) => Some(
                cv.segs
                    .iter()
                    .map(|s| seg(&s.reading, s.surface(), s.selected as i64, s.user_chosen))
                    .collect(),
            ),
            (None, Some(c)) => Some(
                c.segments
                    .iter()
                    .map(|s| seg(&s.reading, &s.surface, 0, false))
                    .collect(),
            ),
            (None, None) => None,
        };
        if let Some(list) = list {
            f.push(("segs", LogValue::List(list)));
        }
        let dict_top = self.c.conversions.first().map(|c| c.text());
        if let Some(d) = &dict_top {
            f.push(("dict_top", LogValue::Str(d.clone())));
        }
        let zt = self
            .c
            .zenz_top
            .clone()
            .filter(|_| self.c.zenz_reading == reading);
        let zenz = match &zt {
            None => "none",
            Some(z) if Some(z) == dict_top.as_ref() => "same",
            Some(_) => "reranked",
        };
        if let Some(z) = zt {
            f.push(("zenz_top", LogValue::Str(z)));
        }
        f.push(("zenz", str_val(zenz)));
        f.push(("resize", LogValue::Int(self.s.log.resize)));
        if self.s.log.start > 0 {
            f.push(("ms", LogValue::Int(self.s.log.now - self.s.log.start)));
        }
        self.emit("commit", f);
        self.remember_recent(text);
        let l = &mut self.s.log;
        l.fix_ref = l.seq;
        l.fix_commit_t = l.now;
        l.fix_bs = 0;
    }

    pub(crate) fn log_cancel(&mut self, how: &'static str) {
        if !self.log_active() || self.s.log.field.limited || !self.is_composing() {
            return;
        }
        let mut f: Fields = vec![("reading", LogValue::Str(self.composing_reading()))];
        if !self.s.log.keys.is_empty() {
            f.push(("keys", LogValue::Str(self.s.log.keys.clone())));
        }
        f.push(("how", str_val(how)));
        self.emit("cancel", f);
    }

    pub(crate) fn log_switch(&mut self, to_japanese: bool) {
        if !self.log_active() {
            return;
        }
        let before = take_last(self.s.log.recent.clone(), CTX_LEN);
        let by = self.s.log.by.clone();
        self.emit(
            "switch",
            vec![
                ("to", str_val(if to_japanese { "ja" } else { "en" })),
                ("by", str_val(&by)),
                ("before", LogValue::Str(before)),
            ],
        );
    }

    /// 直接入力（日本語オフ）で打った 1 文字。空白・句読点は語の区切り
    pub(crate) fn log_direct_char(&mut self, c: u16) {
        if !self.log_active() || self.s.log.field.limited {
            return;
        }
        self.flush_fix();
        // 印の無い欄は、語も「前の文」（switch の before）も溜めない
        if !self.log_direct_active() {
            return;
        }
        if is_ws(c) {
            self.flush_direct_word("space");
            self.remember_recent(&[c]);
        } else if is_letter_or_digit(c) || c == b'_' as u16 || c == b'-' as u16 || c == b'\'' as u16
        {
            let l = &mut self.s.log;
            l.direct_word.push(c);
            l.direct_word.truncate(MAX_KEYS);
            if l.direct_run.len() < MAX_KEYS {
                l.direct_run.push(c);
            }
        } else {
            self.close_direct_word("punct");
            let l = &mut self.s.log;
            if l.direct_run.len() < MAX_KEYS {
                l.direct_run.push(c);
            }
        }
    }

    fn close_direct_word(&mut self, end: &'static str) {
        let l = &mut self.s.log;
        if l.direct_word.is_empty() {
            return;
        }
        if l.direct_words.len() < MAX_DIRECT_WORDS {
            l.direct_words.push((l.direct_word.clone(), end));
        }
        l.direct_word.clear();
    }

    /// 溜めた語を書き出す。空白までの一続き全体が鍵に見えるときは捨てる。
    /// 一続きは、鍵に見える語を含まないときだけ「前の文」（switch の before）に足す（捨てた語が before から漏れないように）
    pub(crate) fn flush_direct_word(&mut self, end: &'static str) {
        self.close_direct_word(end);
        let l = &mut self.s.log;
        let words = std::mem::take(&mut l.direct_words);
        let run = std::mem::take(&mut l.direct_run);
        let secret = looks_like_secret(&run);
        if !self.log_direct_active() {
            return;
        }
        if !secret && !words.iter().any(|(w, _)| looks_like_secret(w)) {
            self.remember_recent(&run);
        }
        if words.is_empty() || secret {
            return;
        }
        for (w, e) in words {
            if !looks_like_secret(&w) {
                self.emit(
                    "direct",
                    vec![("text", LogValue::Str(w)), ("end", str_val(e))],
                );
            }
        }
    }
}
