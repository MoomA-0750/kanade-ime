//! 共通試験（docs/GOLDEN.md）の engine の層を Rust のエンジンで流し、記録と比べる（`kanade-tool golden check`）。
//! host の層は `golden_host` が kanade-host で流す。知らない op・辞書の場面は「未対応」として数える（飛ばしとは分ける。合格にも含めない）。
//! 本物の辞書の場面（`dict: system`）は KANADE_DICT_DIR の辞書で流す。辞書が無ければ「飛ばし」に数える（試験は失敗にする）

use kanade_dict::{EmojiShortcodes, Snippets};
use kanade_engine::{
    CandidateSource, Engine, EngineSettings, FakeSource, FieldKind, ImeCommand, InputEvent,
    KeyInput, LogField, LogValue, WidthTarget,
};
use kanade_text::{u16s, U16String};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// ファイル 1 つの結果
#[derive(Debug, Default)]
pub struct GoldenReport {
    pub name: String,
    /// engine の層の場面の数・一致した数
    pub scenes: usize,
    pub matched: usize,
    /// 許した違い（allowed.json）で一致とみなした場面
    pub allowed: usize,
    /// 比べたステップの数（違いが出た場面は、その手前まで）
    pub steps: usize,
    /// 未対応（host の層・知らない op・知らない辞書）
    pub unsupported: usize,
    /// 飛ばし（辞書が無いなど。今は無い）
    pub skipped: usize,
    /// host の層の場面の数・一致した数・比べたステップの数
    pub host_scenes: usize,
    pub host_matched: usize,
    pub host_steps: usize,
    pub diffs: Vec<String>,
}

impl GoldenReport {
    pub fn ok(&self) -> bool {
        self.scenes == self.matched && self.host_scenes == self.host_matched && self.skipped == 0
    }

    pub fn summary(&self) -> String {
        format!(
            "{}: engine の層 {}/{} 場面一致（ステップ {}、許した違い {}）、host の層 {}/{} 場面一致（ステップ {}）。未対応 {}、飛ばし {}",
            self.name, self.matched, self.scenes, self.steps, self.allowed, self.host_matched, self.host_scenes, self.host_steps, self.unsupported, self.skipped
        )
    }
}

/// `testdata/golden/*.jsonl`（名前の順）
pub fn golden_files(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root.join("testdata/golden"))
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// 許す違い（`testdata/golden/allowed.json`）: `[{"file","id","step","cmds","consumed"?,"why"}]`。
/// そのステップで Rust が出したものが `cmds`（と `consumed`）と同じなら、一致とみなして先へ進む
#[derive(Debug, Default)]
pub struct Allowed(Vec<Value>);

impl Allowed {
    pub fn load(root: &Path) -> Result<Allowed, String> {
        let p = root.join("testdata/golden/allowed.json");
        if !p.exists() {
            return Ok(Allowed::default());
        }
        let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("allowed.json: {e}"))?;
        let list = v.as_array().ok_or("allowed.json は配列")?.clone();
        for a in &list {
            if a["why"].as_str().map_or(true, str::is_empty) {
                return Err(format!("allowed.json に理由（why）の無い要素: {a}"));
            }
        }
        Ok(Allowed(list))
    }

    fn permits(&self, file: &str, id: &str, step: usize, cmds: &Value, consumed: &Value) -> bool {
        self.0.iter().any(|a| {
            a["file"] == file
                && a["id"] == id
                && a["step"] == step
                && a["cmds"] == *cmds
                && (a.get("consumed").is_none() || a["consumed"] == *consumed)
        })
    }
}

pub(crate) enum Outcome {
    Match { steps: usize, allowed: bool },
    Differ { steps: usize, diff: String },
    Unsupported(String),
    Skipped(String),
}

pub fn check_golden_file(path: &Path, allowed: &Allowed) -> Result<GoldenReport, String> {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rep = GoldenReport {
        name: name.clone(),
        ..Default::default()
    };
    for (n, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let j: Value =
            serde_json::from_str(line).map_err(|e| format!("{name} {} 行目: {e}", n + 1))?;
        let host = j["layer"] == "host";
        if j["layer"] != "engine" && !host {
            rep.unsupported += 1;
            continue;
        }
        if host {
            rep.host_scenes += 1;
        } else {
            rep.scenes += 1;
        }
        let outcome = if host { crate::golden_host::run_scene(&name, &j) } else { run_scene(&name, &j, allowed) };
        match outcome {
            Outcome::Match { steps, allowed } => {
                if host {
                    rep.host_matched += 1;
                    rep.host_steps += steps;
                } else {
                    rep.matched += 1;
                    rep.steps += steps;
                }
                rep.allowed += allowed as usize;
            }
            Outcome::Differ { steps, diff } => {
                if host {
                    rep.host_steps += steps;
                } else {
                    rep.steps += steps;
                }
                if rep.diffs.len() < 20 {
                    rep.diffs.push(diff);
                }
            }
            Outcome::Skipped(why) => {
                if host {
                    rep.host_scenes -= 1;
                } else {
                    rep.scenes -= 1;
                }
                rep.skipped += 1;
                if rep.diffs.len() < 20 {
                    rep.diffs.push(format!("飛ばし {}: {why}", j["id"]));
                }
            }
            Outcome::Unsupported(why) => {
                if host {
                    rep.host_scenes -= 1;
                } else {
                    rep.scenes -= 1;
                }
                rep.unsupported += 1;
                if rep.diffs.len() < 20 {
                    rep.diffs.push(format!("未対応 {}: {why}", j["id"]));
                }
            }
        }
    }
    Ok(rep)
}

fn s16(v: &Value) -> Result<U16String, String> {
    v.as_str()
        .map(u16s)
        .ok_or_else(|| format!("文字列でない: {v}"))
}

fn strings(v: &Value) -> Result<Vec<U16String>, String> {
    v.as_array()
        .ok_or_else(|| format!("配列でない: {v}"))?
        .iter()
        .map(s16)
        .collect()
}

fn b(v: &Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("真偽でない: {v}"))
}

fn int(v: &Value) -> Result<i64, String> {
    v.as_i64().ok_or_else(|| format!("整数でない: {v}"))
}

/// `settings` の全欄（既定値に頼らない）
pub fn settings_of(j: &Value) -> Result<EngineSettings, String> {
    let prefix = s16(&j["emojiPrefix"])?;
    Ok(EngineSettings {
        full_width_symbols: b(&j["fullWidthSymbols"])?,
        live_conversion: b(&j["liveConversion"])?,
        candidate_count: int(&j["candidateCount"])? as i32,
        punctuation: s16(&j["punctuation"])?,
        pair_brackets: b(&j["pairBrackets"])?,
        prediction: b(&j["prediction"])?,
        prediction_count: int(&j["predictionCount"])? as i32,
        emoji_shortcodes: b(&j["emojiShortcodes"])?,
        emoji_prefix: *prefix.first().ok_or("emojiPrefix が空")?,
        emoji_prefix_twice: b(&j["emojiPrefixTwice"])?,
    })
}

fn snippets_of(v: &Value) -> Result<Snippets, String> {
    let lines: Vec<String> = v
        .as_array()
        .ok_or("snippets は配列")?
        .iter()
        .map(|x| {
            x.as_str()
                .map(str::to_string)
                .ok_or("snippets の要素は文字列")
        })
        .collect::<Result<_, _>>()?;
    Ok(Snippets::parse(&lines.join("\n")))
}

fn key_of(k: &str) -> Option<KeyInput> {
    let u = u16s(k);
    if u.len() == 1 {
        return Some(KeyInput::Text(u[0]));
    }
    Some(match k {
        "{BS}" => KeyInput::Backspace,
        "{ENT}" => KeyInput::Enter,
        "{SP}" => KeyInput::Space,
        "{SSP}" => KeyInput::ShiftSpace,
        "{ESC}" => KeyInput::Escape,
        "{TAB}" => KeyInput::Tab,
        "{U}" => KeyInput::Up,
        "{D}" => KeyInput::Down,
        "{L}" => KeyInput::Left,
        "{R}" => KeyInput::Right,
        "{HOME}" => KeyInput::Home,
        "{END}" => KeyInput::End,
        "{DEL}" => KeyInput::DeleteForward,
        "{SL}" => KeyInput::ShiftLeft,
        "{SR}" => KeyInput::ShiftRight,
        "{OTH}" => KeyInput::Other,
        "{F6}" => KeyInput::ConvertWidth(WidthTarget::Hiragana),
        "{F7}" => KeyInput::ConvertWidth(WidthTarget::Katakana),
        "{F8}" => KeyInput::ConvertWidth(WidthTarget::HalfKatakana),
        "{F9}" => KeyInput::ConvertWidth(WidthTarget::FullAlnum),
        "{F10}" => KeyInput::ConvertWidth(WidthTarget::HalfAlnum),
        _ => return None,
    })
}

fn st(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

fn sts(v: &[U16String]) -> Vec<String> {
    v.iter().map(|s| st(s)).collect()
}

/// 命令の JSON（docs/GOLDEN.md の engine の層。全欄を既定値なしで）
pub fn cmd_json(c: &ImeCommand) -> Value {
    match c {
        ImeCommand::SetComposing {
            text,
            segment_lengths,
            focused,
            cursor,
        } => {
            json!({"c":"compose","text":st(text),"segs":segment_lengths,"focus":focused,"cursor":cursor})
        }
        ImeCommand::Commit(t) => json!({"c":"commit","text":st(t)}),
        ImeCommand::ModeChanged(on) => json!({"c":"mode","on":on}),
        ImeCommand::ShowCandidates {
            candidates,
            selected,
            anchor_offset,
            labels,
            prediction,
        } => {
            json!({"c":"cands","candidates":sts(candidates),"selected":selected,"anchor":anchor_offset,
            "labels":labels.iter().map(|l| l.as_ref().map(|s| st(s))).collect::<Vec<_>>(),"prediction":prediction})
        }
        ImeCommand::ReplaceBeforeCursor {
            expected,
            typed,
            replacement,
        } => {
            json!({"c":"replace","expected":st(expected),"typed":st(&[*typed]),"replacement":st(replacement)})
        }
        ImeCommand::HideCandidates => json!({"c":"hidecands"}),
        ImeCommand::RequestRerank {
            id,
            left_context,
            reading,
            candidates,
            right_context,
            sentence,
        } => {
            json!({"c":"rerank","id":id,"left":st(left_context),"reading":st(reading),"candidates":sts(candidates),
            "right":st(right_context),"sentence":sentence})
        }
        ImeCommand::RequestPredictionRank {
            id,
            left_context,
            items,
        } => json!({"c":"predRank","id":id,"left":st(left_context),
            "items":items.iter().map(|(r, s)| vec![st(r), st(s)]).collect::<Vec<_>>()}),
    }
}

pub(crate) fn new_engine(j: &Value) -> Result<Engine, Outcome> {
    let bad = |e: String| Outcome::Unsupported(e);
    let source: Option<Arc<dyn CandidateSource>> = match j["dict"]["kind"].as_str() {
        Some("none") => None,
        Some("fake") => Some(Arc::new(FakeSource::new(
            j["dict"]["predict"].as_bool().unwrap_or(false),
        ))),
        Some("system") => Some(system_source(&j["dict"])?),
        other => return Err(bad(format!("辞書 {other:?}"))),
    };
    let settings = settings_of(&j["settings"]).map_err(bad)?;
    let mut e = Engine::new(settings, source, EmojiShortcodes::default_table());
    e.set_snippets(snippets_of(&j["snippets"]).map_err(bad)?);
    Ok(e)
}

/// 本物の辞書の場面で使うファイル（記録の `sha256` と比べる）
const SYSTEM_FILES: [&str; 6] = ["system.kdic", "connection.kcon", "pos.kpos", "symbol.ksym", "emoji.ksym", "english.ksym"];

/// 辞書のフォルダから一度だけ読むもの（場面ごとに変換器と学習は作り直す）
struct SystemParts {
    dir: PathBuf,
    sha: std::collections::BTreeMap<String, String>,
    symbols: Arc<kanade_dict::SymbolTable>,
    emoji: Arc<kanade_dict::SymbolTable>,
    english: Arc<kanade_dict::SymbolTable>,
    /// 逆引きの辞書（再変換の場面だけで使う。無くてもほかの場面は流す）
    reverse_sha: Result<String, String>,
}

fn system_parts() -> Result<&'static SystemParts, String> {
    static PARTS: std::sync::OnceLock<Result<SystemParts, String>> = std::sync::OnceLock::new();
    PARTS
        .get_or_init(|| {
            let dir = crate::dict_dir()?;
            let mut sha = std::collections::BTreeMap::new();
            for f in SYSTEM_FILES {
                sha.insert(f.to_string(), crate::sha256_hex(&dir.join(f)).map_err(|e| format!("{f}: {e}"))?);
            }
            let table = |f: &str| -> Result<Arc<kanade_dict::SymbolTable>, String> {
                let t = std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{f}: {e}"))?;
                Ok(Arc::new(kanade_dict::SymbolTable::parse(&t)))
            };
            let reverse_sha = crate::sha256_hex(&dir.join("reverse.kdic")).map_err(|e| format!("reverse.kdic: {e}"));
            Ok(SystemParts { reverse_sha, symbols: table("symbol.ksym")?, emoji: table("emoji.ksym")?, english: table("english.ksym")?, sha, dir })
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn system_source(d: &Value) -> Result<Arc<dyn CandidateSource>, Outcome> {
    let p = system_parts().map_err(Outcome::Skipped)?;
    let reverse = d["reverse"].as_bool().unwrap_or(false);
    let want: std::collections::BTreeMap<String, String> = d["sha256"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let mut have = p.sha.clone();
    if reverse {
        have.insert("reverse.kdic".into(), p.reverse_sha.clone().map_err(Outcome::Skipped)?);
    }
    if want != have {
        return Err(Outcome::Differ { steps: 0, diff: format!("辞書が記録と違う: 記録 {want:?}、今 {:?}", p.sha) });
    }
    let io = |e: std::io::Error| Outcome::Skipped(e.to_string());
    let converter = kanade_convert::KanaKanjiConverter::new(
        kanade_dict::SystemDictionary::open(p.dir.join("system.kdic")).map_err(io)?,
        kanade_dict::ConnectionMatrix::open(p.dir.join("connection.kcon")).map_err(io)?,
    );
    let pos = kanade_dict::PosTable::read(&std::fs::read(p.dir.join("pos.kpos")).map_err(io)?)
        .map_err(|e| Outcome::Skipped(format!("pos.kpos: {e:?}")))?;
    let now = d["now"].as_str().and_then(kanade_engine::DateTime::parse);
    let mut s = kanade_engine::DictSource::new(
        converter,
        kanade_convert::Segmenter::new(pos),
        p.symbols.clone(),
        p.emoji.clone(),
        kanade_engine::DateCandidates::new(now),
        p.english.clone(),
    );
    let user = d["userDict"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join("\n"));
    s.set_user_dictionary(kanade_dict::UserDictionary::parse(&user.unwrap_or_default()));
    s.set_learning(Some(kanade_dict::LearningHistory::default()));
    if reverse {
        s.set_reverse(Some(kanade_dict::ReverseDictionary::new(
            kanade_dict::SystemDictionary::open(p.dir.join("reverse.kdic")).map_err(io)?,
        )));
    }
    s.typo_correction.store(d["typo"].as_bool().unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
    Ok(Arc::new(s))
}

/// エンジンの呼び出し 1 回（記録のステップを読んだもの）
#[derive(Clone)]
enum Op {
    Handle(KeyInput),
    CommitAll(String),
    Reset,
    Ctx(U16String, U16String),
    Rerank(i64, Vec<U16String>),
    PredRank(i64, Vec<U16String>),
    Settings(EngineSettings),
    ClearRerankCache,
    Snippets(Snippets),
    // 入力の記録（docs/GOLDEN.md「入力の記録」）
    Field(LogField),
    Flush,
    Source(String),
    By(String),
    Voice {
        mode: String,
        model: String,
        text: U16String,
        audio_ms: i64,
    },
    VoiceCmd(String),
    ResetDirect,
    Reconvert(U16String),
    /// 答えは ret（run_scene で比べる）。ここでは呼ぶだけ
    ReadingOf(U16String),
}

fn string(v: &Value, name: &str) -> Result<String, String> {
    v[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{name} が無い"))
}

/// ステップ 1 つを読む。知らない op は Err
fn parse_op(s: &Value) -> Result<Op, String> {
    Ok(match s["op"].as_str().unwrap_or("") {
        "key" => {
            let k = s["k"].as_str().ok_or("k が無い")?;
            Op::Handle(key_of(k).ok_or_else(|| format!("知らない印 {k}"))?)
        }
        "select" => Op::Handle(KeyInput::SelectCandidate(int(&s["index"])? as i32)),
        "mode" => Op::Handle(KeyInput::SetJapanese(b(&s["on"])?)),
        "toggle" => Op::Handle(KeyInput::ToggleJapanese),
        "replaceLast" => Op::Handle(KeyInput::ReplaceLast {
            text: s16(&s["text"])?,
            count: int(&s["count"])? as i32,
        }),
        "commitAll" => Op::CommitAll(s["how"].as_str().ok_or("how が無い")?.to_string()),
        "reset" => Op::Reset,
        "ctx" => Op::Ctx(s16(&s["left"])?, s16(&s["right"])?),
        "rerank" => Op::Rerank(int(&s["id"])?, strings(&s["ranked"])?),
        "predRank" => Op::PredRank(int(&s["id"])?, strings(&s["ranked"])?),
        "settings" => Op::Settings(settings_of(&s["settings"])?),
        "clearRerankCache" => Op::ClearRerankCache,
        "snippets" => Op::Snippets(snippets_of(&s["snippets"])?),
        "field" => Op::Field(LogField {
            kind: match s["kind"].as_str() {
                Some("normal") => FieldKind::Normal,
                Some("plain") => FieldKind::Plain,
                Some("secret") => FieldKind::Secret,
                Some("nolearn") => FieldKind::NoLearn,
                Some("unknown") => FieldKind::Unknown,
                k => return Err(format!("知らない入力欄の種類 {k:?}")),
            },
            app: string(s, "app")?,
            fld: string(s, "fld")?,
            limited: b(&s["limited"])?,
        }),
        "flush" => Op::Flush,
        "source" => Op::Source(string(s, "src")?),
        "by" => Op::By(string(s, "by")?),
        "voice" => Op::Voice {
            mode: string(s, "mode")?,
            model: string(s, "model")?,
            text: s16(&s["text"])?,
            audio_ms: int(&s["audioMs"])?,
        },
        "voiceCmd" => Op::VoiceCmd(string(s, "cmd")?),
        "resetDirect" => Op::ResetDirect,
        "reconvert" => Op::Reconvert(s16(&s["text"])?),
        "readingOf" => Op::ReadingOf(s16(&s["text"])?),
        op => return Err(format!("知らない op {op}")),
    })
}

/// 1 つの op を流して、(cmds, consumed) を返す
fn exec(e: &mut Engine, op: Op, t: i64) -> (Vec<ImeCommand>, Option<bool>) {
    match op {
        Op::Handle(k) => {
            let r = e.handle(k, t);
            (r.commands, Some(r.consumed))
        }
        Op::CommitAll(how) => (e.commit_all(&how, t), None),
        Op::Reset => {
            e.reset(t);
            (Vec::new(), None)
        }
        Op::Ctx(l, r) => {
            e.set_context(l, r);
            (Vec::new(), None)
        }
        Op::Rerank(id, ranked) => (e.on_reranked(id, ranked, t), None),
        Op::PredRank(id, ranked) => (e.on_predictions_ranked(id, ranked, t), None),
        Op::Settings(st) => {
            e.set_settings(st);
            (Vec::new(), None)
        }
        Op::ClearRerankCache => {
            e.clear_rerank_cache();
            (Vec::new(), None)
        }
        Op::Snippets(sn) => {
            e.set_snippets(sn);
            (Vec::new(), None)
        }
        Op::Field(f) => {
            e.set_log_field(f, t);
            (Vec::new(), None)
        }
        Op::Flush => {
            e.flush_log(t);
            (Vec::new(), None)
        }
        Op::Source(src) => {
            e.set_log_source(&src);
            (Vec::new(), None)
        }
        Op::By(by) => {
            e.set_log_by(&by);
            (Vec::new(), None)
        }
        Op::Voice {
            mode,
            model,
            text,
            audio_ms,
        } => {
            e.log_voice(&mode, &model, &text, audio_ms, t);
            (Vec::new(), None)
        }
        Op::VoiceCmd(cmd) => {
            e.log_voice_command(&cmd, t);
            (Vec::new(), None)
        }
        Op::Reconvert(text) => match e.reconvert(&text) {
            Some(cmds) => (cmds, Some(true)),
            None => (Vec::new(), Some(false)),
        },
        Op::ReadingOf(text) => {
            std::hint::black_box(e.reading_of(&text));
            (Vec::new(), None)
        }
        Op::ResetDirect => {
            e.reset_direct_typed(t);
            (Vec::new(), None)
        }
    }
}

fn log_value(v: &LogValue) -> Value {
    match v {
        LogValue::Str(s) => Value::String(st(s)),
        LogValue::Int(n) => json!(n),
        LogValue::Bool(b) => json!(b),
        LogValue::Null => Value::Null,
        LogValue::List(l) => Value::Array(l.iter().map(log_value).collect()),
        LogValue::Map(m) => Value::Object(m.iter().map(|(k, v)| (k.to_string(), log_value(v))).collect()),
    }
}

/// 入力の記録の出来事の JSON（`t` と `seq` を除く。docs/GOLDEN.md）
pub fn event_json(e: &InputEvent) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("ev".into(), Value::String(e.ev.into()));
    for (k, v) in &e.fields {
        if *k != "seq" {
            m.insert(k.to_string(), log_value(v));
        }
    }
    Value::Object(m)
}

/// ステップ 1 つを流して、(cmds, consumed) を返す。知らない op は Err
pub(crate) fn apply(e: &mut Engine, s: &Value) -> Result<(Vec<ImeCommand>, Option<bool>), String> {
    let t = s["t"].as_i64().unwrap_or(0);
    Ok(exec(e, parse_op(s)?, t))
}

/// 速さの物差し（手順 7）の結果
pub struct EngineBench {
    pub scenes: usize,
    /// `handle` 1 回ごとの時間（ナノ秒。温めの 1 周を除く）
    pub handle_ns: Vec<u64>,
    /// 1 周の時間の平均（ミリ秒。温めの 1 周を除く）
    pub round_ms: f64,
}

/// engine 層の場面を `rounds` 周流し、`handle` 1 回ごとの時間を測る（dictool の bench-engine と同じ数え方。最初の 1 周は温め）
pub fn bench_engine(files: &[PathBuf], rounds: usize) -> Result<EngineBench, String> {
    struct Scene {
        json: Value,
        steps: Vec<(Op, i64)>,
    }
    let mut scenes = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let j: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
            if j["layer"] != "engine" {
                continue;
            }
            let steps = j["steps"]
                .as_array()
                .ok_or("steps が無い")?
                .iter()
                .map(|s| parse_op(s).map(|o| (o, s["t"].as_i64().unwrap_or(0))))
                .collect::<Result<Vec<_>, _>>()?;
            scenes.push(Scene { json: j, steps });
        }
    }
    let mut handle_ns = Vec::new();
    let mut total = 0f64;
    for r in 0..rounds {
        let start = std::time::Instant::now();
        for sc in &scenes {
            let mut e = new_engine(&sc.json).map_err(|_| "場面のエンジンを作れない".to_string())?;
            for (op, t) in &sc.steps {
                let op = op.clone();
                let is_handle = matches!(op, Op::Handle(_));
                let t0 = std::time::Instant::now();
                let out = exec(&mut e, op, *t);
                let d = t0.elapsed().as_nanos() as u64;
                std::hint::black_box(out);
                if r > 0 && is_handle {
                    handle_ns.push(d);
                }
            }
        }
        if r > 0 {
            total += start.elapsed().as_secs_f64() * 1000.0;
        }
    }
    Ok(EngineBench {
        scenes: scenes.len(),
        handle_ns,
        round_ms: total / (rounds.max(2) - 1) as f64,
    })
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 600 {
        format!("{}…", s.chars().take(600).collect::<String>())
    } else {
        s
    }
}

fn run_scene(file: &str, j: &Value, allowed: &Allowed) -> Outcome {
    let id = j["id"].as_str().unwrap_or("?");
    let mut e = match new_engine(j) {
        Ok(e) => e,
        Err(o) => return o,
    };
    let Some(steps) = j["steps"].as_array() else {
        return Outcome::Unsupported("steps が無い".into());
    };
    // 知らない op が 1 つでもあれば、流す前に未対応にする
    for s in steps {
        let op = s["op"].as_str().unwrap_or("");
        let known = [
            "key",
            "select",
            "mode",
            "toggle",
            "replaceLast",
            "commitAll",
            "reset",
            "ctx",
            "rerank",
            "predRank",
            "settings",
            "clearRerankCache",
            "snippets",
            "field",
            "flush",
            "source",
            "by",
            "voice",
            "voiceCmd",
            "resetDirect",
            "reconvert",
            "readingOf",
        ];
        if !known.contains(&op) {
            return Outcome::Unsupported(format!("知らない op {op}"));
        }
    }
    let record = j["record"].as_bool().unwrap_or(false);
    e.set_recording(record);
    let mut used_allowed = false;
    for (i, s) in steps.iter().enumerate() {
        // 読みを返すだけの op（答えは ret。命令は無い）
        if s["op"] == "readingOf" {
            let text = match s16(&s["text"]) {
                Ok(t) => t,
                Err(err) => return Outcome::Unsupported(format!("ステップ {i}: {err}")),
            };
            let got = e.reading_of(&text).map_or(Value::Null, |r| Value::String(String::from_utf16_lossy(&r)));
            if got != s["ret"] {
                return Outcome::Differ {
                    steps: i,
                    diff: format!("{file} {id} ステップ {i} readingOf {}\n    Kotlin: {}\n    Rust:   {}", s["text"], s["ret"], got),
                };
            }
            continue;
        }
        let (cmds, consumed) = match apply(&mut e, s) {
            Ok(x) => x,
            Err(err) => return Outcome::Unsupported(format!("ステップ {i}: {err}")),
        };
        // 入力の記録の出来事（記録を取る場面だけ。許す違いの対象にしない）
        let events = e.drain_events();
        if record {
            let got = Value::Array(events.iter().map(event_json).collect());
            if got != s["log"] {
                return Outcome::Differ {
                    steps: i,
                    diff: format!(
                        "{file} {id} ステップ {i} op={} の log\n    Kotlin: {}\n    Rust:   {}",
                        s["op"],
                        short(&s["log"]),
                        short(&got)
                    ),
                };
            }
        }
        let got = Value::Array(cmds.iter().map(cmd_json).collect());
        let got_consumed = consumed.map_or(Value::Null, Value::Bool);
        let want_consumed = s.get("consumed").cloned().unwrap_or(Value::Null);
        if got != s["cmds"] || got_consumed != want_consumed {
            if allowed.permits(file, id, i, &got, &got_consumed) {
                used_allowed = true;
                continue;
            }
            let mut op = s.clone();
            if let Some(o) = op.as_object_mut() {
                o.remove("cmds");
            }
            return Outcome::Differ {
                steps: i,
                diff: format!(
                    "{file} {id} ステップ {i} {}\n    Kotlin: {} consumed={}\n    Rust:   {} consumed={}",
                    op,
                    short(&s["cmds"]),
                    want_consumed,
                    short(&got),
                    got_consumed
                ),
            };
        }
    }
    Outcome::Match {
        steps: steps.len(),
        allowed: used_allowed,
    }
}

/// `log-json.txt` を Rust の書き手とバイトで比べる（log_json.rs）
pub fn log_json_check(root: &Path) -> Result<(usize, Vec<String>), String> {
    crate::log_json::check(root)
}
