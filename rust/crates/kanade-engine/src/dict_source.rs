//! 本物の辞書とラティスによる候補（Kotlin の `DictionaryCandidateSource`・`DateCandidates`・`EnglishSpelling`）。
//! 文全体は N-best を文節に分けて返す。
//!
//! 写していないもの: 打ち間違いの直し（`typoCorrection`。フリック専用で既定オフ、同点の順が Java の HashMap に依存）、
//! 音声の文へのユーザー辞書の当てはめ（`applyUserWords`。音声と一緒にフェーズ 3b）。
//! 日付の候補は時刻を外から渡す（固定なら [`DateCandidates::new`]、常駐するなら引くたびに今を返す [`DateCandidates::with_clock`]。エンジンは時計を持たない）

use crate::types::{CandidateSource, Conversion, Segment};
use kanade_convert::{Candidate, ExtraWords, KanaKanjiConverter, Segmenter};
use kanade_dict::{LearningHistory, ReverseDictionary, SymbolTable, UserDictionary};
use kanade_text::{brackets, u16s, width, U16String};
use std::sync::{Arc, Mutex, RwLock};

/// 記号の候補を差し込む位置（ラティスの上位 3 件の後ろ）
const SYMBOL_POSITION: usize = 3;
/// 文節の候補でラティスから取る数（同じ読みの辞書の語は、これとは別に全部足す）
const LATTICE_CANDIDATES: usize = 60;
const TIME_READINGS: [&str; 3] = ["いま", "じこく", "げんざいじこく"];

// ---- 日付 ----

/// 壁時計の時刻（分まで。日付の候補に使う）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl DateTime {
    /// `2026-11-30T09:05`（秒以降は無視する）
    pub fn parse(s: &str) -> Option<DateTime> {
        let (d, t) = s.split_once('T')?;
        let mut d = d.splitn(3, '-');
        let mut t = t.split(':');
        Some(DateTime {
            year: d.next()?.parse().ok()?,
            month: d.next()?.parse().ok()?,
            day: d.next()?.parse().ok()?,
            hour: t.next()?.parse().ok()?,
            minute: t.next()?.get(..2)?.parse().ok()?,
        })
    }

    /// 1970-01-01 からの日数
    fn days(&self) -> i64 {
        days_from_civil(self.year as i64, self.month, self.day)
    }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// 日付・時刻の候補（Mozc の DateRewriter と同じ考え方）。時刻が無ければ何も出さない
#[derive(Clone, Default)]
pub struct DateCandidates {
    now: Option<DateTime>,
    /// 引くたびに今の時刻を返す時計（あれば `now` より優先する。常駐するエンジンが日をまたいでも合うように）
    clock: Option<Arc<dyn Fn() -> Option<DateTime> + Send + Sync>>,
}

impl std::fmt::Debug for DateCandidates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DateCandidates").field("now", &self.now).field("clock", &self.clock.is_some()).finish()
    }
}

impl DateCandidates {
    pub fn new(now: Option<DateTime>) -> Self {
        DateCandidates { now, clock: None }
    }

    /// 引くたびに `clock` を呼んで今の時刻を得る
    pub fn with_clock(clock: impl Fn() -> Option<DateTime> + Send + Sync + 'static) -> Self {
        DateCandidates { now: None, clock: Some(Arc::new(clock)) }
    }

    pub fn lookup(&self, reading: &[u16]) -> Vec<U16String> {
        let Some(t) = self.clock.as_ref().map_or(self.now, |c| c()) else { return Vec::new() };
        let r = String::from_utf16_lossy(reading);
        let offset = match r.as_str() {
            "きょう" | "ほんじつ" => Some(0),
            "あした" | "あす" | "みょうにち" => Some(1),
            "あさって" => Some(2),
            "きのう" | "さくじつ" => Some(-1),
            "おととい" | "いっさくじつ" => Some(-2),
            _ => None,
        };
        if let Some(o) = offset {
            return dates(t.days() + o);
        }
        let out: Vec<String> = match r.as_str() {
            "いま" | "じこく" | "げんざいじこく" => {
                let h12 = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
                vec![
                    format!("{}:{:02}", t.hour, t.minute),
                    format!("{}時{}分", t.hour, t.minute),
                    format!("{}{}時{}分", if t.hour < 12 { "午前" } else { "午後" }, h12, t.minute),
                ]
            }
            "ことし" => vec![format!("{}年", t.year), reiwa(t.year)],
            "らいねん" => vec![format!("{}年", t.year + 1), reiwa(t.year + 1)],
            "きょねん" => vec![format!("{}年", t.year - 1), reiwa(t.year - 1)],
            "こんげつ" => vec![format!("{}月", t.month), format!("{}年{}月", t.year, t.month)],
            _ => Vec::new(),
        };
        out.iter().map(|s| u16s(s)).collect()
    }
}

fn reiwa(year: i32) -> String {
    if year == 2019 {
        "令和元年".into()
    } else {
        format!("令和{}年", year - 2018)
    }
}

fn dates(days: i64) -> Vec<U16String> {
    let (y, m, d) = civil_from_days(days);
    // 1970-01-01 は木曜（ISO の月曜を 0 とすると 3）
    let dow = ["月", "火", "水", "木", "金", "土", "日"][(days + 3).rem_euclid(7) as usize];
    [
        format!("{y}/{m:02}/{d:02}"),
        format!("{y}-{m:02}-{d:02}"),
        format!("{y}年{m}月{d}日"),
        format!("{m}月{d}日（{dow}）"),
        format!("{m}/{d}（{dow}）"),
        format!("{}{m}月{d}日", reiwa(y as i32)),
    ]
    .iter()
    .map(|s| u16s(s))
    .collect()
}

// ---- 英語の表記 ----

/// カタカナの読み（ひらがなにしたもの）→英語の表記。表に無ければ長音の有る無しを試し、表の語 2〜3 個に分けてつなぐ
pub struct EnglishSpelling {
    table: Arc<SymbolTable>,
}

const MIN_PART: usize = 2;

fn upper_first(w: &[u16]) -> U16String {
    let mut out = w.to_vec();
    if let Some(c) = w.first().and_then(|&c| char::from_u32(c as u32)) {
        // Kotlin の uppercaseChar（1 文字から 1 文字）。複数文字になるものは変えない
        let mut up = c.to_uppercase();
        if let (Some(u), None) = (up.next(), up.next()) {
            if (u as u32) < 0x10000 {
                out[0] = u as u32 as u16;
            }
        }
    }
    out
}

fn starts_upper(w: &[u16]) -> bool {
    w.first()
        .and_then(|&c| char::from_u32(c as u32))
        .is_some_and(|c| c.is_uppercase())
}

impl EnglishSpelling {
    pub fn new(table: Arc<SymbolTable>) -> Self {
        EnglishSpelling { table }
    }

    pub fn lookup(&self, reading: &[u16]) -> Vec<U16String> {
        if reading.is_empty() || !reading.iter().all(|&c| (0x3041..=0x3096).contains(&c) || c == 0x30FC) {
            return Vec::new();
        }
        let d = self.direct(reading);
        if !d.is_empty() {
            return d.to_vec();
        }
        self.compound(reading)
    }

    fn direct(&self, reading: &[u16]) -> &[U16String] {
        let hit = self.table.lookup(reading);
        if !hit.is_empty() {
            return hit;
        }
        let variant: U16String = if reading.last() == Some(&0x30FC) {
            reading[..reading.len() - 1].to_vec()
        } else {
            let mut v = reading.to_vec();
            v.push(0x30FC);
            v
        };
        if variant.len() >= 2 {
            self.table.lookup(&variant)
        } else {
            &[]
        }
    }

    fn compound(&self, reading: &[u16]) -> Vec<U16String> {
        if reading.len() < 4 {
            return Vec::new();
        }
        let Some(parts) = self.split(reading, 3) else { return Vec::new() };
        let words: Vec<&U16String> = parts.iter().map(|p| &self.direct(p)[0]).collect();
        let join = |ws: Vec<U16String>| ws.join(&[0x20u16][..]);
        let joined = join(words.iter().map(|w| w.to_vec()).collect());
        let title = join(words.iter().map(|w| upper_first(w)).collect());
        let mut out = if words.iter().any(|w| starts_upper(w)) { vec![title, joined] } else { vec![joined, title] };
        out.dedup();
        out
    }

    fn split(&self, reading: &[u16], max_parts: usize) -> Option<Vec<U16String>> {
        if !self.direct(reading).is_empty() {
            return Some(vec![reading.to_vec()]);
        }
        if max_parts <= 1 || reading.len() < MIN_PART * 2 {
            return None;
        }
        for cut in (MIN_PART..=reading.len() - MIN_PART).rev() {
            let head = &reading[..cut];
            if self.direct(head).is_empty() {
                continue;
            }
            if let Some(rest) = self.split(&reading[cut..], max_parts - 1) {
                let mut v = vec![head.to_vec()];
                v.extend(rest);
                return Some(v);
            }
        }
        None
    }
}

// ---- 候補 ----

struct Learned {
    history: Option<LearningHistory>,
    /// 最後に学習が変わったときの、学習の語（ラティスに入れたものと同じ並び。予測の前方一致に使う）
    entries: Vec<(U16String, U16String)>,
    changed: bool,
}

/// 辞書とラティスによる [`CandidateSource`]
pub struct DictSource {
    converter: RwLock<KanaKanjiConverter>,
    segmenter: Segmenter,
    symbols: Arc<SymbolTable>,
    emoji: Arc<SymbolTable>,
    dates: DateCandidates,
    english: EnglishSpelling,
    user: RwLock<Vec<(U16String, U16String)>>,
    learned: Mutex<Learned>,
    reverse: Option<ReverseDictionary>,
    /// 学習しないよう求める入力欄にいるあいだ true
    pub learning_paused: std::sync::atomic::AtomicBool,
    /// フリック入力の打ち間違いの直しを混ぜるか（Kotlin の `typoCorrection`。フリック専用）
    pub typo_correction: std::sync::atomic::AtomicBool,
}

fn distinct(v: Vec<U16String>) -> Vec<U16String> {
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|s| seen.insert(s.clone())).collect()
}

fn with_prefix<'a>(entries: &'a [(U16String, U16String)], prefix: &[u16]) -> impl Iterator<Item = (U16String, U16String)> + 'a {
    let prefix = prefix.to_vec();
    entries
        .iter()
        .filter(move |(r, _)| r.len() > prefix.len() && r.starts_with(&prefix))
        .cloned()
}

impl DictSource {
    pub fn new(
        converter: KanaKanjiConverter,
        segmenter: Segmenter,
        symbols: Arc<SymbolTable>,
        emoji: Arc<SymbolTable>,
        dates: DateCandidates,
        english: Arc<SymbolTable>,
    ) -> Self {
        DictSource {
            converter: RwLock::new(converter),
            segmenter,
            symbols,
            emoji,
            dates,
            english: EnglishSpelling::new(english),
            user: RwLock::new(Vec::new()),
            learned: Mutex::new(Learned { history: None, entries: Vec::new(), changed: false }),
            reverse: None,
            learning_paused: Default::default(),
            typo_correction: Default::default(),
        }
    }

    fn conv(&self) -> std::sync::RwLockReadGuard<'_, KanaKanjiConverter> {
        self.converter.read().unwrap_or_else(|e| e.into_inner())
    }

    fn learned(&self) -> std::sync::MutexGuard<'_, Learned> {
        self.learned.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// ユーザー辞書を差し替える。ラティスにも入れる
    /// `&self`（エンジンと作業のスレッドが `Arc` で共有していても、設定の読み直しで呼べる）
    pub fn set_user_dictionary(&self, dict: UserDictionary) {
        self.converter.write().unwrap_or_else(|e| e.into_inner()).user_dictionary = ExtraWords::new(dict.entries.clone());
        *self.user.write().unwrap_or_else(|e| e.into_inner()) = dict.entries;
    }

    /// 学習を差し替える（None なら学習しない）
    pub fn set_learning(&self, history: Option<LearningHistory>) {
        let entries = history.as_ref().map(|h| h.as_dictionary().entries).unwrap_or_default();
        self.converter.write().unwrap_or_else(|e| e.into_inner()).learned_dictionary = ExtraWords::new(entries.clone());
        *self.learned() = Learned { history, entries, changed: false };
    }

    pub fn set_reverse(&mut self, reverse: Option<ReverseDictionary>) {
        self.reverse = reverse;
    }

    /// 学習を空にする（学習しているときだけ。保存したほうがよい印を付ける）。学習していなければ false
    pub fn clear_learning(&self, max_entries: usize) -> bool {
        if self.learned().history.is_none() {
            return false;
        }
        self.set_learning(Some(LearningHistory::new(max_entries)));
        self.learned().changed = true;
        true
    }

    /// 学習が変わったか（保存したほうがよい）。読むと下ろす
    pub fn take_learning_changed(&self) -> bool {
        std::mem::take(&mut self.learned().changed)
    }

    /// 保存に失敗したときに、印を立て直す（次の保存でやり直す）
    pub fn mark_learning_changed(&self) {
        self.learned().changed = true;
    }

    /// 学習の保存の形（学習しないなら None）
    pub fn learning_text(&self) -> Option<String> {
        self.learned().history.as_ref().map(|h| h.write())
    }

    fn user_lookup(&self, reading: &[u16]) -> Vec<U16String> {
        self.user.read().unwrap_or_else(|e| e.into_inner()).iter().filter(|(r, _)| r == reading).map(|(_, s)| s.clone()).collect()
    }

    fn head_variants(&self, conv: &KanaKanjiConverter, top: Option<&kanade_convert::Candidate>) -> Vec<U16String> {
        let Some(top) = top else { return Vec::new() };
        if top.words.len() < 2 {
            return Vec::new();
        }
        let tail: U16String = top.words[1..].iter().flat_map(|w| w.surface.iter().copied()).collect();
        conv.exact_words(&top.words[0].reading)
            .into_iter()
            .map(|mut w| {
                w.extend_from_slice(&tail);
                w
            })
            .collect()
    }

    fn width_variant(s: &[u16]) -> Option<U16String> {
        if width::has_full_width_ascii(s) {
            Some(width::to_half_width_ascii(s))
        } else if width::has_half_width_ascii(s) {
            Some(width::to_full_width_ascii(s))
        } else {
            None
        }
    }

    fn typo_on(&self) -> bool {
        self.typo_correction.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// 打ち間違いを直した候補を、コスト（直したぶんを足したもの）の順に混ぜる。ただし上位3件には、打ったままの読みの
    /// 変換を少なくとも1つ残す（azooKey と同じ保険）。2 つ目は打ったままの読みの変換か
    fn with_typos(&self, conv: &KanaKanjiConverter, reading: &[u16], n_best: Vec<Candidate>) -> Vec<(Candidate, bool)> {
        if !self.typo_on() || n_best.is_empty() {
            return n_best.into_iter().map(|c| (c, false)).collect();
        }
        let typos: Vec<Candidate> = conv
            .typo_corrections(reading, 3)
            .into_iter()
            .filter(|t| !n_best.iter().any(|c| c.text() == t.text()))
            .collect();
        if typos.is_empty() {
            return n_best.into_iter().map(|c| (c, false)).collect();
        }
        let mut merged: Vec<(Candidate, bool)> = n_best.iter().cloned().map(|c| (c, false)).chain(typos.into_iter().map(|c| (c, true))).collect();
        merged.sort_by_key(|(c, _)| c.cost); // 安定（Kotlin の sortedBy）
        if merged.iter().take(3).all(|(c, _)| !n_best.contains(c)) {
            let first = &n_best[0];
            let at = merged.iter().position(|(c, _)| c == first).expect("打ったままの 1 位");
            let x = merged.remove(at);
            merged.insert(2, x);
        }
        // Kotlin は `c !in nBest`（同じ語・コストのものが nBest にあれば直していない扱い）
        merged.into_iter().map(|(c, _)| { let corrected = !n_best.contains(&c); (c, corrected) }).collect()
    }

    fn predict_words(&self, prefix: &[u16], n: usize) -> Vec<(U16String, U16String)> {
        let mut user: Vec<(U16String, U16String)> = with_prefix(&self.user.read().unwrap_or_else(|e| e.into_inner()), prefix).collect();
        user.extend(with_prefix(&self.learned().entries, prefix));
        user.sort_by_key(|(r, _)| r.len()); // 安定な並べ替え（Kotlin の sortedBy）
        user.extend(self.conv().predict_words(prefix, n, |id| self.segmenter.predictable(id)));
        let mut seen = std::collections::HashSet::new();
        user.into_iter().filter(|(_, s)| seen.insert(s.clone())).take(n).collect()
    }
}

impl CandidateSource for DictSource {
    fn convert(&self, reading: &[u16], n: i32) -> Vec<Conversion> {
        let list: Vec<Conversion> = {
            let conv = self.conv();
            let n_best = conv.convert(reading, n.max(0) as usize);
            self.with_typos(&conv, reading, n_best)
                .into_iter()
                .map(|(c, corrected)| {
                    // 文節の読みを、打った読みから切り出し直す（直しは 1 字を 1 字に替えるだけなので、長さは変わらない）
                    let mut pos = 0usize;
                    let segments = self
                        .segmenter
                        .segments(&c.words)
                        .into_iter()
                        .map(|s| {
                            let end = (pos + s.reading.len()).min(reading.len());
                            let r = reading[pos.min(end)..end].to_vec();
                            pos += s.reading.len();
                            Segment { reading: r, surface: s.surface }
                        })
                        .collect();
                    Conversion { segments, corrected }
                })
                .collect()
        };
        // カタカナの語（英語の表記がある）が文節に分かれていたら、1 つの文節にまとめる
        let katakana = width::to_katakana(reading);
        if let Some(top) = list.first() {
            if top.segments.len() > 1 && top.text() == katakana && !self.english.lookup(reading).is_empty() {
                let mut out = vec![Conversion::new(vec![Segment { reading: reading.to_vec(), surface: katakana }])];
                out.extend(list.into_iter().skip(1));
                return out;
            }
        }
        list
    }

    fn segment_candidates(&self, reading: &[u16], n: i32) -> Vec<U16String> {
        let conv = self.conv();
        let n_best = conv.convert(reading, (n.max(0) as usize).max(LATTICE_CANDIDATES));
        let lattice: Vec<U16String> = n_best.iter().map(|c| c.text()).collect();
        let dates = self.dates.lookup(reading);
        let mut base = self.user_lookup(reading);
        base.extend(lattice.iter().take(SYMBOL_POSITION).cloned());
        base.push(reading.to_vec());
        base.push(width::to_katakana(reading));
        // 打ち間違いを直した候補は、打ったままの読みの上位3件とひらがな・カタカナの後ろに置く
        if self.typo_on() {
            base.extend(conv.typo_corrections(reading, 3).iter().map(|c| c.text()));
        }
        base.extend(brackets::alternatives(reading));
        base.extend(self.english.lookup(reading));
        base.extend(dates.iter().cloned());
        base.extend(self.symbols.lookup(reading).iter().cloned());
        base.extend(self.emoji.lookup(reading).iter().cloned());
        base.extend(lattice.iter().skip(SYMBOL_POSITION).cloned());
        base.extend(conv.exact_words(reading));
        base.extend(self.head_variants(&conv, n_best.first()));
        // 日付・時刻には全角/半角の別の形を足さない
        let mut out = Vec::with_capacity(base.len() * 2);
        for s in base {
            let v = if dates.contains(&s) { None } else { Self::width_variant(&s) };
            out.push(s);
            out.extend(v);
        }
        distinct(out)
    }

    fn label_for(&self, reading: &[u16], candidate: &[u16]) -> Option<U16String> {
        let has = |list: &[U16String]| list.iter().any(|s| s == candidate);
        let symbols = self.symbols.lookup(reading);
        let label = if has(&self.user_lookup(reading)) {
            "ユーザー辞書"
        } else if candidate == reading && reading.iter().any(|&c| (0x3041..=0x3096).contains(&c)) {
            "ひらがな"
        } else if candidate == width::to_katakana(reading).as_slice() && candidate != reading {
            "カタカナ"
        } else if has(&self.dates.lookup(reading)) {
            if TIME_READINGS.iter().any(|t| u16s(t) == reading) { "時刻" } else { "日付" }
        } else if has(self.emoji.lookup(reading)) {
            "絵文字"
        } else if has(&self.english.lookup(reading)) {
            "英語"
        } else if has(symbols)
            || symbols.contains(&width::to_half_width_ascii(candidate))
            || symbols.contains(&width::to_full_width_ascii(candidate))
        {
            if width::has_half_width_ascii(candidate) {
                "記号・半角"
            } else if width::has_full_width_ascii(candidate) {
                "記号・全角"
            } else {
                "記号"
            }
        } else if width::has_full_width_ascii(candidate) {
            "全角"
        } else if width::has_half_width_ascii(candidate) {
            "半角"
        } else {
            return None;
        };
        Some(u16s(label))
    }

    fn set_learning_paused(&self, paused: bool) {
        self.learning_paused.store(paused, std::sync::atomic::Ordering::Relaxed);
    }

    fn learn(&self, reading: &[u16], surface: &[u16]) {
        if self.learning_paused.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut l = self.learned();
        let Some(h) = l.history.as_ref() else { return };
        if h.learn(reading, surface) {
            let entries = h.as_dictionary().entries;
            self.converter.write().unwrap_or_else(|e| e.into_inner()).learned_dictionary = ExtraWords::new(entries.clone());
            l.entries = entries;
            l.changed = true;
        }
    }

    fn predict_with_readings(&self, reading: &[u16], n: i32) -> Vec<(U16String, U16String)> {
        let n = n.max(0) as usize;
        let w = self.predict_words(reading, n);
        if !w.is_empty() {
            return w;
        }
        let Some(top) = self.convert(reading, 1).into_iter().next() else { return Vec::new() };
        if top.segments.len() < 2 {
            return Vec::new();
        }
        let (last, head) = top.segments.split_last().unwrap();
        let head_reading: U16String = head.iter().flat_map(|s| s.reading.iter().copied()).collect();
        let head_surface: U16String = head.iter().flat_map(|s| s.surface.iter().copied()).collect();
        self.predict_words(&last.reading, n)
            .into_iter()
            .map(|(r, w)| ([head_reading.as_slice(), &r].concat(), [head_surface.as_slice(), &w].concat()))
            .collect()
    }

    fn cost(&self, reading: &[u16], text: &[u16]) -> Option<i32> {
        let c = self.conv().convert_with_prefix(reading, text)?;
        (c.text() == text).then_some(c.cost)
    }
    fn convert_with_prefix(&self, reading: &[u16], prefix: &[u16]) -> Option<Conversion> {
        let c = self.conv().convert_with_prefix(reading, prefix)?;
        Some(Conversion::new(
            self.segmenter
                .segments(&c.words)
                .into_iter()
                .map(|s| Segment { reading: s.reading, surface: s.surface })
                .collect(),
        ))
    }

    fn reverse_reading(&self, text: &[u16]) -> Option<U16String> {
        self.reverse.as_ref()?.reading_of(text)
    }

    fn is_learned(&self, reading: &[u16], surface: &[u16]) -> bool {
        self.learned().history.as_ref().and_then(|h| h.lookup(reading)).as_deref() == Some(surface)
    }

    fn pinned(&self, reading: &[u16]) -> Vec<U16String> {
        let mut v = self.user_lookup(reading);
        if let Some(s) = self.learned().history.as_ref().and_then(|h| h.lookup(reading)) {
            v.push(s);
        }
        distinct(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::lossy;

    #[test]
    fn date_clock_is_asked_every_time() {
        let day = Arc::new(std::sync::atomic::AtomicU32::new(30));
        let d2 = day.clone();
        let d = DateCandidates::with_clock(move || DateTime::parse(&format!("2026-11-{:02}T09:05", d2.load(std::sync::atomic::Ordering::SeqCst))));
        assert_eq!(lossy(&d.lookup(&u16s("きょう"))[0]), "2026/11/30");
        day.store(29, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(lossy(&d.lookup(&u16s("きょう"))[0]), "2026/11/29");
    }

    #[test]
    fn dates_and_times() {
        let d = DateCandidates::new(DateTime::parse("2026-11-30T09:05"));
        let l = |r: &str| d.lookup(&u16s(r)).iter().map(|s| lossy(s)).collect::<Vec<_>>();
        assert_eq!(l("きょう")[3], "11月30日（月）");
        assert_eq!(l("あした")[0], "2026/12/01");
        assert_eq!(l("おととい")[5], "令和8年11月28日");
        assert_eq!(l("いま"), vec!["9:05", "9時5分", "午前9時5分"]);
        assert_eq!(l("らいねん"), vec!["2027年", "令和9年"]);
        assert!(l("てんき").is_empty());
        assert!(DateCandidates::default().lookup(&u16s("きょう")).is_empty());
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29) + 1), (2024, 3, 1));
    }

    #[test]
    fn english_compound() {
        let e = EnglishSpelling::new(Arc::new(SymbolTable::parse("わーるど\tworld\tWorld\nかっぷ\tcup\nあっぷる\tApple\n")));
        let l = |r: &str| e.lookup(&u16s(r)).iter().map(|s| lossy(s)).collect::<Vec<_>>();
        assert_eq!(l("わーるどかっぷ"), vec!["world cup", "World Cup"]);
        assert_eq!(l("あっぷるかっぷ"), vec!["Apple Cup", "Apple cup"]);
        assert_eq!(l("あっぷる"), vec!["Apple"]);
        assert_eq!(l("わーるどー"), vec!["world", "World"]);
        assert!(l("アップル").is_empty());
    }
}
