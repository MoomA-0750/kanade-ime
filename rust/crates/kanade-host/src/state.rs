//! host の錠の中の状態。**エンジンを呼ぶのはこのファイルの関数だけ**（`engine` の欄はこのモジュールの外から触れない）。
//! 呼ぶたびに、時計から `now_ms` を取り、出来事を記録の口へ流し、依頼の命令を受け箱へ回す（Kotlin の `run`）

use crate::host::Client;
use crate::jobs::Jobs;
use crate::winkey::{KeyStyle, WinKeyMapper};
use kanade_engine::{AppRule, Engine, FieldKind, ImeCommand, InputEvent, KeyInput, LogField};
use kanade_text::U16String;
use kanade_voice::VoiceSession;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;
pub type RequestListener = Box<dyn Fn(&ImeCommand) + Send + Sync>;
pub type LogSink = Box<dyn FnMut(Vec<InputEvent>) + Send>;
pub type EarconSink = Arc<dyn Fn(kanade_voice::earcon::Kind) + Send + Sync>;
pub type DiagLog = Arc<dyn Fn(&str) + Send + Sync>;

/// 標準の「確定と切り替えだけ残す」アプリ（名前に含まれていれば当たる。小文字で比べる。Kotlin の `LogField.DEFAULT_LIMITED_APPS`）
pub const DEFAULT_LIMITED_APPS: &str = "terminal,iterm,alacritty,kitty,wezterm,konsole,foot,ghostty,warp,windowsterminal,cmd.exe,powershell,pwsh,putty,termux,tmux,1password,bitwarden,keepass,lastpass,dashlane,enpass,proton.pass";

pub fn is_limited_app(app: &str, list: &str) -> bool {
    if app.is_empty() {
        return false;
    }
    let a = app.to_lowercase();
    list.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).any(|s| a.contains(&s))
}

/// 錠の外から差し替えられる、エンジンを呼ぶときの周り
pub(crate) struct Env {
    pub clock: Clock,
    /// 音声の時計（単調。golden では `clock` と同じ）
    pub voice_clock: Clock,
    pub jobs: Arc<Jobs>,
    pub listener: RwLock<Option<RequestListener>>,
}

/// アプリごとの打ち始めの状態
#[derive(Default)]
pub(crate) struct StartState {
    /// 設定の app_rules
    pub rules: Vec<AppRule>,
    pub app_names: HashMap<u32, String>,
    pub titles: HashMap<u32, String>,
    /// fcitx5 のアドオンのつなぎ（打ち始めは `enter` で決める）
    pub fcitx_fronts: HashSet<u32>,
    /// focus 1 を受けて、まだアプリの分からない相手
    pub entering: HashSet<u32>,
    /// フォーカスのある相手
    pub focused: Option<u32>,
    /// 今いる場所（アプリと、当たっている規則）。変わったときだけ規則のモードにそろえ、そのあと本人が切り替えたら触らない
    pub place: Option<(String, Option<AppRule>)>,
    /// キーを押して初めて気づいたタイトルの変化（相手と、そろえるモード）。次のキーが切り替えのキーなら捨てる
    pub late: Option<(u32, bool)>,
}

impl StartState {
    pub fn forget(&mut self, id: u32) {
        self.titles.remove(&id);
        self.app_names.remove(&id);
        self.entering.remove(&id);
        if self.late.is_some_and(|(c, _)| c == id) {
            self.late = None;
        }
    }
}

/// 打っている途中に別のつなぎ（`taker`）へ移って、エンジンから捨てた文字。`owner` の欄には未確定のまま残っているかもしれない（SPEC 8-19）
pub(crate) struct Orphan {
    pub(crate) owner: Arc<dyn Client>,
    pub(crate) taker: Arc<dyn Client>,
    pub(crate) text: U16String,
    pub(crate) at: i64,
}

/// host の錠の中の、音声以外の状態（エンジン・つなぎ・`active` など）。VoiceSession には `VoiceHost` 越しに渡す
pub struct Core {
    engine: Engine,
    env: Arc<Env>,
    sink: Option<LogSink>,
    pub(crate) mapper: WinKeyMapper,
    pub(crate) active: Option<Arc<dyn Client>>,
    pub(crate) orphan: Option<Orphan>,
    pub(crate) fields: HashMap<u32, LogField>,
    /// アプリごとの打ち始め（SPEC 2-6。つなぎは id で持つ）
    pub(crate) start: StartState,
    /// fcitx5・macOS のつなぎ（録音キーを教える相手。入った順）
    pub(crate) fcitx: Vec<Arc<dyn Client>>,
    /// 録音を取り消した Esc を取ったか（離しもアプリへ渡さない）
    pub(crate) esc_taken: bool,
    pub start_mode: String,
    pub(crate) voice_keys: (String, String),
    pub(crate) mac_switch_keys: String,
    pub(crate) remote_apps: String,
    pub limited_apps: String,
    /// 効果音を鳴らす口（音声。試験では鳴らした名前を集める）
    pub(crate) earcon: Option<EarconSink>,
    /// engine.log へ 1 行（音声の様子）
    pub(crate) diag: Option<DiagLog>,
}

impl Core {
    pub(crate) fn new(engine: Engine, env: Arc<Env>) -> Self {
        Core {
            engine,
            env,
            sink: None,
            mapper: WinKeyMapper::new(),
            active: None,
            orphan: None,
            fields: HashMap::new(),
            start: StartState::default(),
            fcitx: Vec::new(),
            esc_taken: false,
            start_mode: "LAST".into(),
            // DesktopSettings の既定（録音キー）
            voice_keys: ("F12,Alt_R".into(), "Control+Alt+space".into()),
            mac_switch_keys: "KANADE".into(),
            remote_apps: String::new(),
            limited_apps: DEFAULT_LIMITED_APPS.into(),
            earcon: None,
            diag: None,
        }
    }

    pub fn key_style(&self) -> KeyStyle {
        self.mapper.key_style
    }

    pub fn set_log_sink(&mut self, sink: Option<LogSink>) {
        self.sink = sink;
    }

    // ---- 読むだけ ----

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    // ---- エンジンの状態を変える呼び出し（この下だけがエンジンを呼ぶ） ----

    pub(crate) fn now(&self) -> i64 {
        (self.env.clock)()
    }

    /// 呼んだ後の共通の片付け: 出来事を記録の口へ
    fn after(&mut self) {
        let ev = self.engine.drain_events();
        if !ev.is_empty() {
            if let Some(s) = &mut self.sink {
                s(ev);
            }
        }
    }

    /// 命令のうち、DLL に送らずエンジンで済ませるもの（並べ替えの依頼）を片付け、残りを返す
    pub(crate) fn run(&self, commands: Vec<ImeCommand>) -> Vec<ImeCommand> {
        commands
            .into_iter()
            .filter(|c| match c {
                ImeCommand::RequestRerank { .. } => {
                    self.notify(c);
                    self.env.jobs.push_rerank(c.clone());
                    false
                }
                ImeCommand::RequestPredictionRank { .. } => {
                    self.notify(c);
                    self.env.jobs.push_prediction(c.clone());
                    false
                }
                _ => true,
            })
            .collect()
    }

    fn notify(&self, c: &ImeCommand) {
        if let Some(l) = self.env.listener.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            l(c);
        }
    }

    /// `handle`。依頼は片付けた後の命令と `consumed`
    pub(crate) fn handle(&mut self, input: KeyInput) -> (Vec<ImeCommand>, bool) {
        let now = self.now();
        let r = self.engine.handle(input, now);
        self.after();
        (self.run(r.commands), r.consumed)
    }

    pub(crate) fn commit_all(&mut self) -> Vec<ImeCommand> {
        let now = self.now();
        let c = self.engine.commit_all("focus", now);
        self.after();
        self.run(c)
    }

    pub(crate) fn reset(&mut self) {
        let now = self.now();
        self.engine.reset(now);
        self.after();
    }

    /// 選んでいる文字の再変換（始められなければ None）
    pub(crate) fn reconvert(&mut self, selected: &[u16]) -> Option<Vec<ImeCommand>> {
        let c = self.engine.reconvert(selected);
        self.after();
        c.map(|c| self.run(c))
    }

    pub(crate) fn set_context(&mut self, left: U16String, right: U16String) {
        self.engine.set_context(left, right);
    }

    pub(crate) fn set_left_context(&mut self, left: U16String) {
        self.engine.set_left_context(left);
    }

    pub(crate) fn log_voice(&mut self, mode: &str, model: &str, text: &[u16], audio_ms: i64) {
        let now = self.now();
        self.engine.log_voice(mode, model, text, audio_ms, now);
        self.after();
    }

    pub(crate) fn log_voice_command(&mut self, cmd: &str) {
        let now = self.now();
        self.engine.log_voice_command(cmd, now);
        self.after();
    }

    pub(crate) fn voice_now(&self) -> i64 {
        (self.env.voice_clock)()
    }

    pub(crate) fn on_reranked(&mut self, id: i64, ranked: Vec<U16String>) -> Vec<ImeCommand> {
        let now = self.now();
        let c = self.engine.on_reranked(id, ranked, now);
        self.after();
        self.run(c)
    }

    pub(crate) fn on_predictions_ranked(&mut self, id: i64, ranked: Vec<U16String>) -> Vec<ImeCommand> {
        let now = self.now();
        let c = self.engine.on_predictions_ranked(id, ranked, now);
        self.after();
        self.run(c)
    }

    /// 秘密の欄・学習しない欄では、変換の学習をせず、再変換のための読みも覚えない（Kotlin の `useField`）
    pub(crate) fn set_log_field(&mut self, field: LogField) {
        // 種類が分からない間（focus のあと field が届くまで）は、前の欄の扱いのまま
        if field.kind != FieldKind::Unknown {
            let learn = !matches!(field.kind, FieldKind::Secret | FieldKind::NoLearn);
            self.engine.set_remember_readings(learn);
            self.engine.set_learning_paused(!learn);
        }
        let now = self.now();
        self.engine.set_log_field(field, now);
        self.after();
    }

    pub(crate) fn flush_log(&mut self) {
        let now = self.now();
        self.engine.flush_log(now);
        self.after();
    }

    /// 入力の切り替えのきっかけ（`switch` の `by`）を替えて `handle` する（`focus` の始めのモード）
    pub(crate) fn handle_by(&mut self, by: &str, input: KeyInput) -> Vec<ImeCommand> {
        self.engine.set_log_by(by);
        let (c, _) = self.handle(input);
        self.engine.set_log_by("key");
        c
    }

    /// 入力の記録の付け外し（書き手を付けるのは手順 3。いまは golden が使う）
    pub fn set_recording(&mut self, on: bool) {
        self.engine.set_recording(on);
    }

    pub fn flush_and_set_recording(&mut self, on: bool) {
        self.flush_log();
        self.engine.set_recording(on);
    }

    /// 設定を差し替える（並べ替えの覚えも捨てる）
    pub fn set_settings(&mut self, s: kanade_engine::EngineSettings) {
        self.engine.set_settings(s);
    }

    pub fn set_snippets(&mut self, s: kanade_dict::Snippets) {
        self.engine.set_snippets(s);
    }

    pub fn clear_rerank_cache(&mut self) {
        self.engine.clear_rerank_cache();
    }

    /// この入力欄の種類を作る（`field` 行）
    pub(crate) fn field_of(&self, kind: Option<&str>, app: &str, fld: &str) -> LogField {
        LogField {
            kind: FieldKind::parse(kind.unwrap_or("")),
            app: app.to_string(),
            fld: fld.to_string(),
            limited: is_limited_app(app, &self.limited_apps),
        }
    }
}

/// host の錠の中の状態。音声（`voice`）と、それ以外（`core`）に分ける（設計 2 章 C2）。
/// 欄の読み書きは Deref で `core` に届く。**`voice` と `core` を同時に使う所は `let HostState { core, voice } = &mut *st;` と先に分けて取る**
pub struct HostState {
    pub(crate) core: Core,
    pub(crate) voice: Option<VoiceSession<Arc<dyn Client>>>,
}

impl HostState {
    pub(crate) fn new(engine: Engine, env: Arc<Env>) -> Self {
        HostState { core: Core::new(engine, env), voice: None }
    }
}

impl std::ops::Deref for HostState {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.core
    }
}

impl std::ops::DerefMut for HostState {
    fn deref_mut(&mut self) -> &mut Core {
        &mut self.core
    }
}
