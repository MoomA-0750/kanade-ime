//! つながっている DLL・アドオンから届く行を処理して返事の行を作る（Kotlin の `EngineHost`）。
//! 1 つのエンジンをすべてのつなぎで共有する（日本語のオン/オフもアプリをまたいで共通）。入力中の文字は、いまフォーカスのあるつなぎ（`active`）だけが持つ。
//! 別のつなぎからキーが来たら、前の入力は捨てる。命令の形は docs/WINDOWS-PROTOCOL.md。
//!
//! 音声は [`Host::set_voice`] で付ける（付けなければ Kotlin の `voice == null` と同じ動き）。結果は [`Host::voice_event`]。
//! 並べ替えの作業のスレッドは [`Host::start_worker`]（jobs.rs）

use crate::jobs::{Deliver, Jobs, OpenModel, WorkerConfig};
use crate::protocol::{self, java_str, Mods};
use crate::state::{Clock, Core, DiagLog, EarconSink, Env, HostState, LogSink, Orphan, RequestListener};
use crate::voice::VOICE_KEY;
use crate::winkey::{vk, KeyStyle, WinKey, WinToggle};
use kanade_engine::{app_rules, has_japanese_text, AppStart, AppRule, Engine, FieldKind, ImeCommand, KeyInput, LogField, MAX_CONTEXT};
use kanade_text::{u16s, U16String};
use kanade_log::InputLogWriter;
use kanade_voice::{Scheduler, VoiceEvent, VoiceService, VoiceSession, VoiceState};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, Weak};
use std::time::Duration;

/// つながっている DLL（アプリのプロセスごとに 1 つ）。`id` はプロセスの寿命のあいだ一意（使い回さない。つなぎの同一視に使う）
pub trait Client: Send + Sync {
    fn id(&self) -> u32;
    /// 1 行ずつ送る（改行は送る側が足す）。**host の錠の中で呼ばれる**ので、待たない（待ち行列に積むだけ。
    /// 上限を超えたら積み続けずに切る）・host を呼び返さない（`disconnected` は書き手のスレッドから呼ぶ）
    fn send(&self, lines: Vec<String>);
    /// 設定の画面からの頼みごと（admin。取り込み・書き出しのパスを受ける）を受けてよいつなぎか。
    /// ソケットは Windows では隔離されたアプリにも開くので、admin は権限を足さない別の口からだけ受ける（kanade-server）。既定は受ける
    fn may_admin(&self) -> bool {
        true
    }
}

type Admin = Arc<dyn Fn(&str, &str) -> (bool, String) + Send + Sync>;
type Menu = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Host {
    st: Mutex<HostState>,
    env: Arc<Env>,
    on_menu: RwLock<Menu>,
    on_admin: RwLock<Admin>,
    on_app: RwLock<Menu>,
    /// 入力の記録の書き手（付いている間だけ）。錠の順: host の錠 → これ（host の錠の中でこれを取る側は無い。取る側は host の錠を持たずに取る）
    log_writer: Mutex<Option<Arc<InputLogWriter>>>,
    /// 聞き続けるモードで区切っている録音の回（VoiceSession と共有。錠の外で `Audio` を捨てる。Kotlin の `@Volatile listening`）
    voice_listening: Arc<AtomicU32>,
    /// `close` の後の `voice_event` は捨てる
    closed: AtomicBool,
}

pub(crate) fn same(a: &Arc<dyn Client>, b: &Arc<dyn Client>) -> bool {
    a.id() == b.id()
}

fn parse_key(f: &[String], at: usize) -> Option<WinKey> {
    Some(WinKey {
        down: f.get(at)? == "d",
        vk: f.get(at + 1)?.parse().ok()?,
        char: f.get(at + 2)?.parse().ok()?,
        mods: f.get(at + 3)?.parse().ok()?,
        repeat: f.get(at + 4).map(String::as_str) == Some("1"),
    })
}

/// 単調な時計（ms。音声の長押しの判定。Kotlin の `System.nanoTime() / 1_000_000`）
fn mono_clock() -> Clock {
    let start = std::time::Instant::now();
    Arc::new(move || start.elapsed().as_millis() as i64)
}

fn wall_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    })
}

impl Host {
    pub fn new(engine: Engine) -> Host {
        Host::with_clocks(engine, wall_clock(), mono_clock())
    }

    /// 時計を差し替える（試験・共通試験。入力の記録の時刻と音声の時計の両方にこれを使う）
    pub fn with_clock(engine: Engine, clock: Clock) -> Host {
        Host::with_clocks(engine, clock.clone(), clock)
    }

    /// 入力の記録の時計（壁時計）と、音声の時計（単調）を別に渡す
    pub fn with_clocks(engine: Engine, clock: Clock, voice_clock: Clock) -> Host {
        let env = Arc::new(Env { clock, voice_clock, jobs: Arc::new(Jobs::new()), listener: RwLock::new(None) });
        Host {
            st: Mutex::new(HostState::new(engine, env.clone())),
            env,
            on_menu: RwLock::new(Arc::new(|_| {})),
            on_app: RwLock::new(Arc::new(|_| {})),
            on_admin: RwLock::new(Arc::new(|_, _| (false, kanade_strings::t("admin.unavailable", &[])))),
            log_writer: Mutex::new(None),
            voice_listening: Arc::new(AtomicU32::new(0)),
            closed: AtomicBool::new(false),
        }
    }

    // ---- 音声 ----

    /// 音声入力を付ける（Kotlin の `EngineHost(voice = …)`）。前の回は捨てる。付けた後は F12 と `voice` の行を音声が受ける
    pub fn set_voice(&self, service: Box<dyn VoiceService>, scheduler: Box<dyn Scheduler>) {
        let listening = self.voice_listening.clone();
        self.locked(|st| {
            let (commands, idle, ui) = st.voice.as_ref().map_or((true, 60, false), |v| (v.commands_enabled, v.idle_seconds, v.ui_english));
            let mut v = VoiceSession::new(service, scheduler, listening);
            v.commands_enabled = commands;
            v.idle_seconds = idle;
            v.ui_english = ui;
            st.voice = Some(v);
        });
    }

    /// 声のコマンドを受け取る（設定の voice_commands）
    pub fn set_voice_commands(&self, on: bool) {
        self.locked(|st| st.voice.iter_mut().for_each(|v| v.commands_enabled = on));
    }

    /// 聞き続けるモードで、これだけ話さなければ終える（秒。0 なら終えない。設定の continuous_idle_seconds）
    pub fn set_continuous_idle_seconds(&self, s: i32) {
        self.locked(|st| st.voice.iter_mut().for_each(|v| v.idle_seconds = s));
    }

    /// 音声の表示の文を英語にする（Kotlin の `Ui.english`）
    pub fn set_voice_ui_english(&self, on: bool) {
        self.locked(|st| st.voice.iter_mut().for_each(|v| v.ui_english = on));
    }

    /// いまの音声の設定（声のコマンド・聞き続けるモードの無音で終える秒・表示を英語にするか）。音声を付けていなければ `None`（試験用）
    pub fn voice_settings(&self) -> Option<(bool, i32, bool)> {
        self.locked(|st| st.voice.as_ref().map(|v| (v.commands_enabled, v.idle_seconds, v.ui_english)))
    }

    /// 効果音を鳴らす口（録音を始めた・終えた）
    pub fn set_earcon_sink(&self, sink: Option<EarconSink>) {
        self.locked(|st| st.earcon = sink);
    }

    /// 音声の様子を engine.log へ書く口
    pub fn set_diag_log(&self, log: Option<DiagLog>) {
        self.locked(|st| st.diag = log);
    }

    /// 裏のスレッド（録音・認識・予約）から届いた出来事を入れる。録音の塊は、聞き続けるモードの今の回でなければ錠を取らずに捨てる
    pub fn voice_event(&self, ev: VoiceEvent) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        if let VoiceEvent::Audio { rec, .. } = &ev {
            if self.voice_listening.load(Ordering::SeqCst) != *rec {
                return;
            }
        }
        let mut st = self.lock();
        // close は錠の中で印を立てるので、錠を待っていた出来事もここで捨てる（close が戻った後に届けない。F2 の 5）
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let HostState { core, voice } = &mut *st;
        if let Some(v) = voice {
            v.event(core, ev);
        }
    }

    pub fn jobs(&self) -> &Arc<Jobs> {
        &self.env.jobs
    }

    /// 並べ替えの作業のスレッドを起こす（Kotlin の `reranker` を渡すのと同じ。起こすまで依頼は捨てる）。
    /// モデルは最初の仕事のときに作業のスレッドで開く。作業のスレッドには `Weak` だけを渡す（輪にしない。R7）
    pub fn start_worker(self: &Arc<Self>, open: OpenModel, cfg: WorkerConfig) -> std::io::Result<bool> {
        let me: Arc<dyn Deliver> = self.clone();
        let weak: Weak<dyn Deliver> = Arc::downgrade(&me);
        drop(me);
        self.env.jobs.start(open, cfg, weak)
    }

    /// 作業のスレッドを止めて、終わりを 1 秒まで待つ（R7。host の錠は持たない）。終わったら true
    pub fn close(&self) -> bool {
        // 錠の中で印を立ててすぐ放す（待つのは錠の外）。これより後に錠を取った voice_event は何もしない
        {
            let _st = self.lock();
            self.closed.store(true, Ordering::SeqCst);
        }
        self.env.jobs.close(Duration::from_secs(1))
    }

    /// エンジンが出した言語モデルへの依頼を、同じスレッドですぐ知らせる（共通試験用）
    pub fn set_request_listener(&self, l: Option<RequestListener>) {
        *self.env.listener.write().unwrap_or_else(|e| e.into_inner()) = l;
    }

    pub fn set_log_sink(&self, sink: Option<LogSink>) {
        self.locked(|st| st.set_log_sink(sink));
    }

    /// 入力の記録を始める（設定の `input_log` がオンになったとき）。すでに付いていれば先に外す。
    /// 錠の中で書き手の口を付けて記録をオンにする（頭の `start` は `writer.set_header` で呼ぶ側が決める）
    pub fn enable_input_log(&self, writer: Arc<InputLogWriter>) {
        self.disable_input_log();
        let w = writer.clone();
        self.locked(|st| {
            st.set_log_sink(Some(Box::new(move |events| {
                for e in events {
                    w.record(e);
                }
            })));
            st.set_recording(true);
        });
        *self.log_writer.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);
    }

    /// 入力の記録を止める。錠の中で溜まりを流してから記録をオフにし、錠の外で書き手を閉じる（残りを書く）
    pub fn disable_input_log(&self) {
        let w = self.log_writer.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.locked(|st| {
            st.flush_and_set_recording(false);
            st.set_log_sink(None);
        });
        if let Some(w) = w {
            w.close();
        }
    }

    /// 保存の時（30 秒ごと・終わり）: エンジンが溜めている一続きを流して、書き手の待ち行列を書く
    pub fn save_input_log(&self) {
        let w = self.log_writer.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(w) = w {
            self.locked(|st| st.flush_log());
            w.flush();
        }
    }

    /// 記録を全部消す（書き手が無くても。Kotlin の `clear-input-log`）。消したファイルの数
    pub fn clear_input_log(&self, dir: &std::path::Path) -> usize {
        let w = self.log_writer.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match w {
            Some(w) => w.clear_all(),
            None => InputLogWriter::with(dir, Box::new(|| 90), Box::new(|| u64::MAX), jiff_utc(), false).clear_all(),
        }
    }

    pub fn set_on_menu(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        *self.on_menu.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(f);
    }

    pub fn set_on_admin(&self, f: impl Fn(&str, &str) -> (bool, String) + Send + Sync + 'static) {
        *self.on_admin.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(f);
    }

    /// 使ったアプリの名前を知らせる口（設定の画面の「最近使ったアプリ」）。**host の錠の中で呼ばれる**ので待たない
    pub fn set_on_app(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        *self.on_app.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(f);
    }

    fn saw_app(&self, app: &str) {
        if !app.trim().is_empty() {
            let f = self.on_app.read().unwrap_or_else(|e| e.into_inner()).clone();
            f(app);
        }
    }

    /// アプリごとの打ち始めの規則（設定の app_rules）。変わったら場所を忘れて、次にアプリへ入るかタイトルが変わったときから決める
    pub fn set_app_rules(&self, rules: Vec<AppRule>) {
        self.locked(|st| {
            if st.start.rules != rules {
                st.start.rules = rules;
                st.start.place = None;
                st.start.late = None;
                st.start.entering.clear();
            }
        });
    }

    fn lock(&self) -> MutexGuard<'_, HostState> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// host の錠の中で動かす（設定の読み直しなど、キーの処理と重ならないように）。錠は再入しない
    pub fn locked<T>(&self, f: impl FnOnce(&mut HostState) -> T) -> T {
        f(&mut self.lock())
    }

    pub fn set_toggles(&self, toggles: Vec<WinToggle>) {
        self.locked(|st| st.mapper.triggers = toggles);
    }

    pub fn set_key_style(&self, style: KeyStyle) {
        self.locked(|st| st.mapper.key_style = style);
    }

    /// 設定の読み直し（`zenz_mode`）。作業のスレッドが次の仕事から使う
    pub fn set_zenz_correct(&self, on: bool) {
        self.env.jobs.set_correct(on);
    }

    /// 入力の記録で、確定と切り替えだけ残すアプリ（`input_log_limited_apps`）。次の `field` 行から効く
    pub fn set_limited_apps(&self, v: &str) {
        self.locked(|st| st.limited_apps = v.to_string());
    }

    /// 日本語のオン/オフ（前回の状態を戻すとき。Kotlin の `engine.handle(SetJapanese)`）。出た命令は送らない
    pub fn set_japanese(&self, on: bool) {
        self.locked(|st| {
            st.handle(KeyInput::SetJapanese(on));
        });
    }

    pub fn is_japanese(&self) -> bool {
        self.locked(|st| st.engine().japanese())
    }

    pub fn set_start_mode(&self, mode: &str) {
        self.locked(|st| st.start_mode = mode.to_string());
    }

    /// DLL から届いた 1 行を処理する。返事が要るものは `client` に送る
    pub fn on_line(&self, client: &Arc<dyn Client>, line: &str) {
        let f = protocol::decode(line);
        let arg = |i: usize| f.get(i).map(String::as_str);
        // 元の欄が自分で片付けた（reset・commitall）か、打ち続けた・切り替えたら、捨てた文字はもう確定させない
        if matches!(f[0].as_str(), "reset" | "commitall" | "select" | "mode" | "bye") || (f[0] == "key" && arg(2) == Some("d")) {
            let mut st = self.lock();
            st.orphan.take_if(|o| same(&o.owner, client));
        }
        match f[0].as_str() {
            "hello" => {
                let mut st = self.lock();
                client.send(reply(0, &[ImeCommand::ModeChanged(st.engine().japanese())], false));
                if arg(3) == Some("fcitx5") {
                    st.start.fcitx_fronts.insert(client.id());
                }
                // fcitx5 のアドオンと macOS の入力方式には、どの入力方式でも効く録音キーを教える（Windows の DLL は F12 をキーとして送ってくる）
                if matches!(arg(3), Some("fcitx5" | "macos")) {
                    if !st.fcitx.iter().any(|c| same(c, client)) {
                        st.fcitx.push(client.clone());
                    }
                    client.send(voice_keys_lines(&st));
                }
            }
            "test" => {
                let Some(key) = parse_key(&f, 2) else { return };
                let mut st = self.lock();
                let relevant = test(&mut st, client, &key);
                client.send(vec![protocol::encode(&["done", &f[1], if relevant { "1" } else { "0" }])]);
            }
            "key" => {
                let (Some(key), Some(id)) = (parse_key(&f, 2), f.get(1).and_then(|s| s.parse::<i32>().ok())) else { return };
                // 8 欄目（無くてもよい）は、アプリで選んでいる文字（再変換のため）
                let selected = u16s(arg(7).unwrap_or(""));
                let mut st = self.lock();
                client.send(key_line(&mut st, client, id, &key, &selected));
            }
            "commitall" => {
                let Some(id) = f.get(1).and_then(|s| s.parse::<i32>().ok()) else { return };
                let mut st = self.lock();
                activate(&mut st, client);
                let mut cmds = st.commit_all();
                cmds.extend(voice_pending(&mut st, client));
                client.send(reply(id, &cmds, true));
            }
            "ctx" => {
                let mut st = self.lock();
                if !st.engine().is_composing() {
                    let left = u16s(arg(1).unwrap_or(""));
                    let right = u16s(arg(2).unwrap_or(""));
                    let left: U16String = left[left.len().saturating_sub(MAX_CONTEXT)..].to_vec();
                    let right: U16String = right[..right.len().min(MAX_CONTEXT)].to_vec();
                    st.set_context(left, right);
                }
            }
            "reset" => {
                let mut st = self.lock();
                if st.active.as_ref().is_some_and(|a| same(a, client)) {
                    st.reset();
                    // 打っている途中だったので待たせていた音声の文を入れる
                    let pending = voice_pending(&mut st, client);
                    if !pending.is_empty() {
                        client.send(reply(0, &pending, false));
                    }
                }
            }
            // 入力欄の種類（入力の記録のため）。focus 1 のあとと、入力中に変わったと分かったときに送ってくる。
            // 届くまでは「分からない」で、何も記録しない。field <normal|secret|nolearn> <app> <fld>
            "field" => {
                let mut st = self.lock();
                let field = st.field_of(arg(1), arg(2).unwrap_or(""), arg(3).unwrap_or(""));
                st.fields.insert(client.id(), field.clone());
                let kind = field.kind;
                if st.active.as_ref().is_some_and(|a| same(a, client)) {
                    st.set_log_field(field);
                }
                let app = arg(2).unwrap_or("");
                self.saw_app(app);
                let id = client.id();
                // 秘密の欄では場所を動かさない（キーはアプリへ渡るので、そろえても意味が無い）
                if kind != FieldKind::Secret && !st.start.fcitx_fronts.contains(&id) {
                    let unknown = st.start.app_names.insert(id, app.to_string()).is_none();
                    if st.start.entering.remove(&id) {
                        let want = place_start(&mut st, id, true);
                        apply_start(&mut st, client, want);
                    } else if unknown && !st.start.rules.is_empty() && st.start.focused == Some(id) {
                        // field より先にキーが来て、アプリが分からないまま決めていた
                        let want = place_start(&mut st, id, false);
                        apply_start(&mut st, client, want);
                    }
                } else if st.start.entering.remove(&id) {
                    let want = global_start(&st);
                    apply_start(&mut st, client, want);
                }
            }
            // ウィンドウのタイトル（アプリごとの打ち始め。SPEC 2-6）。title <タイトル> [late]。
            // focus 1 のあと field の前と、フォーカスがあるまま変わったときに送ってくる。late はキーを押して初めて変化に気づいた印
            "title" => {
                let mut st = self.lock();
                let id = client.id();
                st.start.titles.insert(id, arg(1).unwrap_or("").to_string());
                // 裏のウィンドウのタイトルの変化（回る記号など）では何もしない。focus 1 の直後は field で決める
                if st.start.focused != Some(id) || st.start.entering.contains(&id) {
                    return;
                }
                let Some(want) = place_start(&mut st, id, false) else { return };
                if arg(2) == Some("late") {
                    st.start.late = Some((id, want));
                } else {
                    apply_start(&mut st, client, Some(want));
                }
            }
            // fcitx5 のアドオン: 入力欄に入った・タイトルが変わった（どの入力方式でも送る）。enter <app> <タイトル> <focus|title>。
            // Linux の英字は fcitx5 の keyboard-us なので、返事は入力方式の切り替え（startim 1 は Kanade、0 は英字）
            "enter" => {
                let mut st = self.lock();
                let id = client.id();
                let app = arg(1).unwrap_or("");
                self.saw_app(app);
                st.start.app_names.insert(id, app.to_string());
                st.start.titles.insert(id, arg(2).unwrap_or("").to_string());
                let Some(want) = place_start(&mut st, id, arg(3) != Some("title")) else { return };
                client.send(vec![
                    protocol::encode(&["c", "0", "startim", if want { "1" } else { "0" }]),
                    protocol::encode(&["done", "0", "0"]),
                ]);
            }
            "focus" => {
                let mut st = self.lock();
                // 入力欄が替わったら、聞き続けるモードは終える
                {
                    let HostState { core, voice } = &mut *st;
                    if let Some(v) = voice {
                        v.blur(core);
                    }
                }
                // 入力欄の種類は、field が届くまで分からない（記録しない）
                st.fields.insert(client.id(), LogField::default());
                if st.active.as_ref().is_some_and(|a| same(a, client)) {
                    st.set_log_field(LogField::default());
                } else {
                    st.flush_log();
                }
                let id = client.id();
                let focus = arg(1) == Some("1");
                st.start.forget(id);
                if !focus && st.start.focused == Some(id) {
                    st.start.focused = None;
                }
                if focus {
                    st.start.focused = Some(id);
                    activate(&mut st, client);
                    // 入力欄が替わったので、前の欄の左右の文脈を捨てる（新しい ctx が届くまで、変換・確定の記録の ctx は空）
                    st.set_context(Vec::new(), Vec::new());
                    // 入力欄に入るたびに、設定の始めのモード（日本語・英字）にそろえる（LAST は前のまま）。
                    // アプリごとの規則があるときは、アプリが分かる field（来なければ最初のキー）で決める。
                    // fcitx5 のアドオンは enter で決める（英字はエンジンの中に無い）
                    let by_field = !st.start.rules.is_empty() && !st.start.fcitx_fronts.contains(&id);
                    let want = if st.start.rules.is_empty() && !st.start.fcitx_fronts.contains(&id) { global_start(&st) } else { None };
                    if by_field {
                        st.start.entering.insert(id);
                    }
                    if !apply_start(&mut st, client, want) {
                        client.send(reply(0, &[ImeCommand::ModeChanged(st.engine().japanese())], false));
                    }
                }
            }
            // 候補の窓で候補をクリックした（数字キーと同じ）。結果はこの DLL へ自分から送る
            "select" => {
                let Some(index) = arg(1).and_then(|s| s.parse::<i32>().ok()) else { return };
                let mut st = self.lock();
                if !st.active.as_ref().is_some_and(|a| same(a, client)) || !st.engine().is_converting() {
                    return;
                }
                let (mut cmds, _) = st.handle(KeyInput::SelectCandidate(index));
                cmds.extend(voice_pending(&mut st, client));
                if !cmds.is_empty() {
                    client.send(reply(0, &cmds, false));
                }
            }
            "mode" => {
                let mut st = self.lock();
                activate(&mut st, client);
                let on = arg(1) == Some("1");
                if st.engine().japanese() != on {
                    let (mut cmds, _) = st.handle(KeyInput::SetJapanese(on));
                    cmds.extend(voice_pending(&mut st, client));
                    client.send(reply(0, &cmds, false));
                }
            }
            // 入力方式に関わらない音声入力（fcitx5 のアドオン・macOS の入力方式が、どの入力方式でも録音キーを見て送る）。
            // voice down <ja|en>・voice up・voice toggle <ja|en>・voice cancel [quiet]・voice blur。結果はこのつなぎへ自分から送る。
            // 音声が付いていなければ何もしない（Kotlin の voice == null と同じ）
            "voice" => {
                let mut st = self.lock();
                voice_line(&mut st, client, &f);
            }
            "menu" => {
                if let Some(action) = arg(1) {
                    let action = action.to_string();
                    let f = self.on_menu.read().unwrap_or_else(|e| e.into_inner()).clone();
                    std::thread::Builder::new()
                        .name("menu".into())
                        .spawn(move || {
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&action)));
                        })
                        .ok();
                }
            }
            // 設定の画面（windows/settings）からの頼みごと。時間のかかるものもあるので別のスレッドで
            "admin" => {
                let id = arg(1).unwrap_or("0").to_string();
                if !client.may_admin() {
                    client.send(vec![protocol::encode(&["admin", &id, "0", "この口では受けられない"])]);
                    return;
                }
                let (a, b) = (arg(2).unwrap_or("").to_string(), arg(3).unwrap_or("").to_string());
                let f = self.on_admin.read().unwrap_or_else(|e| e.into_inner()).clone();
                let client = client.clone();
                let reply_to = client.clone();
                let rid = id.clone();
                let spawned = std::thread::Builder::new().name("admin".into()).spawn(move || {
                    let (ok, message) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&a, &b)))
                        .unwrap_or_else(|_| (false, "失敗".to_string()));
                    client.send(vec![protocol::encode(&["admin", &id, if ok { "1" } else { "0" }, &message])]);
                });
                if spawned.is_err() {
                    // 設定の画面が返事を待ち続けないように
                    reply_to.send(vec![protocol::encode(&["admin", &rid, "0", "失敗"])]);
                }
            }
            "bye" => self.disconnected(client),
            _ => {}
        }
    }

    pub fn disconnected(&self, client: &Arc<dyn Client>) {
        let mut st = self.lock();
        st.fcitx.retain(|c| !same(c, client));
        st.fields.remove(&client.id());
        let id = client.id();
        st.start.fcitx_fronts.remove(&id);
        st.start.forget(id);
        if st.start.focused == Some(id) {
            st.start.focused = None;
        }
        st.orphan.take_if(|o| same(&o.owner, client) || same(&o.taker, client));
        {
            let HostState { core, voice } = &mut *st;
            if let Some(v) = voice {
                v.disconnected(core, client);
            }
        }
        if st.active.as_ref().is_some_and(|a| same(a, client)) {
            st.reset();
            st.active = None;
        }
    }

    /// 並べ替えの答えを届ける（作業のスレッドと、共通試験の答えのステップが呼ぶ。docs/GOLDEN.md）。
    /// いまの `active` へ id 0 で送る。`active` が無ければ捨てる。古い id はエンジンが捨てる
    pub fn deliver_reranked(&self, id: i64, ranked: Vec<U16String>) {
        let mut st = self.lock();
        let Some(target) = st.active.clone() else { return };
        let cmds = st.on_reranked(id, ranked);
        if !cmds.is_empty() {
            target.send(reply(0, &cmds, false));
        }
    }

    /// 予測の並べ替えの答えを届ける（`deliver_reranked` と同じ）
    pub fn deliver_predictions(&self, id: i64, ranked: Vec<U16String>) {
        let mut st = self.lock();
        let Some(target) = st.active.clone() else { return };
        let cmds = st.on_predictions_ranked(id, ranked);
        if !cmds.is_empty() {
            target.send(reply(0, &cmds, false));
        }
    }

    /// 録音キー・macOS の切り替えキー・素通しのアプリを替える。変わったら fcitx5・macOS のつなぎへ教え直す
    pub fn set_voice_keys(&self, hold: &str, toggle: &str) {
        self.update_and_publish(|st| {
            let v = (hold.to_string(), toggle.to_string());
            (st.voice_keys != v).then(|| st.voice_keys = v).is_some()
        });
    }

    pub fn set_mac_switch_keys(&self, v: &str) {
        self.update_and_publish(|st| (st.mac_switch_keys != v).then(|| st.mac_switch_keys = v.to_string()).is_some());
    }

    pub fn set_remote_apps(&self, v: &str) {
        self.update_and_publish(|st| (st.remote_apps != v).then(|| st.remote_apps = v.to_string()).is_some());
    }

    fn update_and_publish(&self, f: impl FnOnce(&mut HostState) -> bool) {
        let mut st = self.lock();
        if f(&mut st) {
            let lines = voice_keys_lines(&st);
            for c in &st.fcitx {
                c.send(lines.clone());
            }
        }
    }
}

// ---- 錠の中で動く関数（`&mut HostState` を受ける。錠は再入しないので、公開の関数が 1 回だけ取る） ----

pub(crate) fn activate(st: &mut Core, client: &Arc<dyn Client>) {
    if !st.active.as_ref().is_some_and(|a| same(a, client)) {
        if st.engine().is_composing() {
            if let Some(owner) = st.active.clone() {
                let (text, at) = (st.engine().composing_text(), st.voice_now());
                st.orphan = Some(Orphan { owner, taker: client.clone(), text, at });
            }
            st.reset();
        }
        st.active = Some(client.clone());
        let f = st.fields.get(&client.id()).cloned().unwrap_or_default();
        st.set_log_field(f);
    }
}

/// OnTestKeyDown/Up の答え: このキーを OnKeyDown/Up まで回してほしいか。
/// 回したキーでも、エンジンが使わなければ OnKeyDown で素通しにする（そのときアプリへ届く）ので、多めに答えてよい
fn test(st: &mut HostState, client: &Arc<dyn Client>, key: &WinKey) -> bool {
    if st.voice.is_some() && key.vk == VOICE_KEY {
        return true;
    }
    // 録音中・聞き続けるモード中の Esc はエンジンが取る（取った Esc は離しも取る）
    if key.vk == vk::ESCAPE {
        let take = if key.down {
            st.voice.as_ref().is_some_and(|v| v.active() && !(v.state() == VoiceState::Listen && st.engine().is_composing()))
        } else {
            st.esc_taken
        };
        if take {
            return true;
        }
    }
    if !key.down {
        return st.mapper.on_key_up_would_toggle(key);
    }
    // 状態（右 Alt と一緒に押したか）は OnKeyDown で同じキーをもう一度通しても同じになるので、ここで進めてよい
    let Some(input) = st.mapper.on_key_down(key) else { return false };
    let mine = st.active.as_ref().is_some_and(|a| same(a, client));
    match input {
        KeyInput::SetJapanese(_) | KeyInput::ToggleJapanese => true,
        _ => {
            let composing = st.engine().is_composing();
            if st.engine().japanese() || (mine && composing) {
                input != KeyInput::Other || (mine && composing)
            } else {
                // 直接入力では、スニペットと絵文字の名前（入り口の文字から）に使う文字だけを回す
                let s = st.engine().settings();
                matches!(input, KeyInput::Text(c) if !st.engine().snippets().is_empty() || (c == s.emoji_lead_char() && s.emoji_shortcodes))
            }
        }
    }
}

// ---- アプリごとの打ち始め（SPEC 2-6） ----

/// Windows のスタート・検索などの画面（タスクバーの explorer は別に見る）
const SHELL_APPS: [&str; 4] = ["searchhost", "startmenuexperiencehost", "shellexperiencehost", "shellhost"];

fn global_start(st: &Core) -> Option<bool> {
    match st.start_mode.as_str() {
        "JAPANESE" => Some(true),
        "ENGLISH" => Some(false),
        _ => None,
    }
}

/// 相手 `id` の今の場所で、そろえるモード（日本語なら true）。触らないなら None。
/// `entering` は入力欄に入ったとき（全体の設定は欄に入るたび、規則は場所が変わったときだけ）
fn place_start(st: &mut Core, id: u32, entering: bool) -> Option<bool> {
    let app = st.start.app_names.get(&id).map_or("", String::as_str);
    let title = st.start.titles.get(&id).map_or("", String::as_str);
    let rule = app_rules::match_rule(&st.start.rules, app, title).cloned();
    let key = app_rules::app_key(app);
    // タスクバー・スタート・検索は通り道。アプリを離れたと数えない（explorer はタイトルの無い窓だけで、フォルダーの窓は数える）
    if rule.is_none() && (SHELL_APPS.contains(&key.as_str()) || (key == "explorer" && title.trim().is_empty())) {
        return if entering { global_start(st) } else { None };
    }
    let start = rule.as_ref().map(|r| r.start);
    let now = Some((key, rule));
    let moved = now != st.start.place;
    st.start.place = now;
    if moved {
        st.start.late = None;
    }
    match start {
        Some(AppStart::Japanese) => moved.then_some(true),
        Some(AppStart::English) => moved.then_some(false),
        _ if entering => global_start(st),
        _ => None,
    }
}

/// モードをそろえる。入力中の文字があるときは触らない
fn switch_start(st: &mut Core, client: &Arc<dyn Client>, want: bool) -> Vec<ImeCommand> {
    let mine = st.active.as_ref().is_some_and(|a| same(a, client));
    if st.engine().japanese() == want || (mine && st.engine().is_composing()) {
        return Vec::new();
    }
    activate(st, client);
    st.handle_by("focus", KeyInput::SetJapanese(want))
}

/// モードをそろえて相手に知らせる。変えなかったら false
fn apply_start(st: &mut Core, client: &Arc<dyn Client>, want: Option<bool>) -> bool {
    let Some(want) = want else { return false };
    let commands = switch_start(st, client, want);
    if commands.is_empty() {
        return false;
    }
    client.send(reply(0, &commands, false));
    true
}

/// キーを処理する前に、待たせていた打ち始めを決める。そろえた分の命令を返す
fn start_before_key(st: &mut Core, client: &Arc<dyn Client>, input: &KeyInput) -> Vec<ImeCommand> {
    let id = client.id();
    if st.start.entering.remove(&id) {
        // field を送らない相手（古いフロント）は、ここで決める
        if let Some(want) = place_start(st, id, true) {
            st.start.late = Some((id, want));
        }
    }
    let Some((target, want)) = st.start.late else { return Vec::new() };
    if target != id || *input == KeyInput::Other {
        return Vec::new();
    }
    st.start.late = None;
    // 切り替えのキーは、見えていたモードからの本人の操作として扱う
    if matches!(input, KeyInput::SetJapanese(_) | KeyInput::ToggleJapanese) {
        return Vec::new();
    }
    switch_start(st, client, want)
}

/// 選んでいる文字の再変換（SPEC 4-9）。始めたら返事を、始めないキー・読めない文字なら None（ふだんのキーの処理へ）。
/// 変換キーと Ctrl+Shift+R（US 配列にもあるキー）は日本語オフでもオンにする。Space・かなキーは日本語オンのときだけ。
/// Space と Ctrl+Shift+R は、アプリのふだんの働き（空白への置き換え・再読み込みなど）を壊さないよう、かなか漢字を含む選択だけ
fn reconvert(st: &mut HostState, client: &Arc<dyn Client>, id: i32, key: &WinKey, selected: &[u16]) -> Option<Vec<String>> {
    if !key.down || key.repeat {
        return None;
    }
    let japanese = st.engine().japanese();
    let wanted = match key.vk {
        vk::CONVERT => true,
        vk::KANA => japanese,
        vk::SPACE => japanese && key.mods == 0 && has_japanese_text(selected),
        vk::R => key.mods == (Mods::CTRL | Mods::SHIFT) && has_japanese_text(selected),
        _ => false,
    };
    if !wanted || st.fields.get(&client.id()).is_some_and(|f| f.kind == FieldKind::Secret) {
        return None;
    }
    // ほかの相手の入力中の文字は activate が捨てる
    if st.active.as_ref().is_some_and(|a| same(a, client)) && st.engine().is_composing() {
        return None;
    }
    if !st.engine().can_reconvert(selected) {
        return None;
    }
    activate(st, client);
    let switched = if st.engine().japanese() { Vec::new() } else { st.handle(KeyInput::SetJapanese(true)).0 };
    let Some(commands) = st.reconvert(selected) else {
        // 始められなければ、ふだんのキーの処理へ（変換キーでオンにした分はここで返す）。
        // Ctrl+Shift+R はアプリのショートカットなので、オンにした分を戻してアプリへ渡す
        if switched.is_empty() {
            return None;
        }
        if key.vk != vk::R {
            return Some(reply(id, &switched, true));
        }
        st.handle(KeyInput::SetJapanese(false));
        return None;
    };
    let mut cmds = switched;
    cmds.extend(commands);
    cmds.extend(voice_pending(st, client));
    Some(reply(id, &cmds, true))
}

fn key_line(st: &mut HostState, client: &Arc<dyn Client>, id: i32, key: &WinKey, selected: &[u16]) -> Vec<String> {
    if st.voice.is_some() && key.vk == VOICE_KEY {
        return voice_key(st, client, id, key);
    }
    if key.vk == vk::ESCAPE {
        if key.down {
            let HostState { core, voice } = &mut *st;
            if voice.as_mut().is_some_and(|v| v.cancel(core, false)) {
                st.esc_taken = true;
                return reply(id, &[], true);
            }
        }
        if !key.down && st.esc_taken {
            st.esc_taken = false;
            return reply(id, &[], true);
        }
    }
    if !selected.is_empty() {
        if let Some(lines) = reconvert(st, client, id, key, selected) {
            return lines;
        }
    }
    let input = if key.down { st.mapper.on_key_down(key) } else { st.mapper.on_key_up(key) };
    let Some(input) = input else { return reply(id, &[], false) };
    let mut cmds = if key.down { start_before_key(st, client, &input) } else { Vec::new() };
    activate(st, client);
    let (handled, consumed) = st.handle(input);
    cmds.extend(handled);
    cmds.extend(voice_pending(st, client));
    reply(id, &cmds, consumed)
}

/// 聞き続けるモードで、打っている途中だったので待たせていた文（打ち終えたら入れる）
fn voice_pending(st: &mut HostState, client: &Arc<dyn Client>) -> Vec<ImeCommand> {
    let HostState { core, voice } = st;
    voice.as_mut().map(|v| v.flush_pending(core, client)).unwrap_or_default()
}

/// 録音キー（Windows の DLL から F12 がキーとして届く）: 長押しは押している間だけ録音、短く押すと聞き続けるモード
fn voice_key(st: &mut HostState, client: &Arc<dyn Client>, id: i32, key: &WinKey) -> Vec<String> {
    let HostState { core, voice } = st;
    let Some(v) = voice else { return reply(id, &[], false) };
    if !key.down {
        v.up(core);
        return reply(id, &[], true);
    }
    if key.repeat {
        return reply(id, &[], true);
    }
    let cmds = v.down(core, client, false);
    reply(id, &cmds, true)
}

/// `voice` の行（Kotlin の `EngineHost.onLine` の "voice"）
fn voice_line(st: &mut HostState, client: &Arc<dyn Client>, f: &[String]) {
    let arg = |i: usize| f.get(i).map(String::as_str);
    let english = arg(2) == Some("en");
    let HostState { core, voice } = st;
    let Some(v) = voice else { return };
    match arg(1) {
        // 録音キーを押した・離した（押し方の判定はエンジンが持つ）
        Some("down") => {
            let cmds = v.down(core, client, english);
            client.send(reply(0, &cmds, false));
        }
        Some("up") => v.up(core),
        // 押すたびに聞き続けるモードを始める・終えるキー
        Some("toggle") => {
            let cmds = v.toggle(core, client, english);
            client.send(reply(0, &cmds, false));
        }
        // 録音を始めた入力欄から離れた
        Some("blur") => v.blur(core),
        Some("cancel") => {
            if !v.cancel(core, arg(2) == Some("quiet"))
                && core.engine().is_composing()
                && core.active.as_ref().is_some_and(|a| same(a, client))
            {
                // 聞き続けるモードで打っている途中の Esc: 入力中の文字のための Esc として扱う
                let (mut cmds, _) = core.handle(KeyInput::Escape);
                cmds.extend(v.flush_pending(core, client));
                client.send(reply(0, &cmds, false));
            }
        }
        // 古いフロント: voice start <ja|en> [hold|tap|none]・voice cue <tap|hold>・voice stop（押し方はフロントが決める）
        Some("start") => {
            let cmds = v.legacy_start(core, client, english, arg(3).unwrap_or("hold"));
            client.send(reply(0, &cmds, false));
        }
        Some("cue") => v.legacy_cue(core, arg(2) == Some("tap")),
        Some("stop") => v.legacy_stop(core),
        _ => {}
    }
}

fn voice_keys_lines(st: &HostState) -> Vec<String> {
    vec![
        protocol::encode(&["c", "0", "voicekeys", &st.voice_keys.0, &st.voice_keys.1, &st.mac_switch_keys, &st.remote_apps]),
        protocol::encode(&["done", "0", "0"]),
    ]
}

/// 命令の行と、最後に `done`。`id` が 0 なら、エンジンから DLL へ自分から送るもの
pub(crate) fn reply(id: i32, commands: &[ImeCommand], consumed: bool) -> Vec<String> {
    let mut lines: Vec<String> = commands
        .iter()
        .filter_map(|c| {
            encode(c).map(|body| {
                let mut fields = vec!["c".to_string(), id.to_string()];
                fields.extend(body);
                protocol::encode(&fields)
            })
        })
        .collect();
    lines.push(protocol::encode(&["done", &id.to_string(), if consumed { "1" } else { "0" }]));
    lines
}

fn encode(c: &ImeCommand) -> Option<Vec<String>> {
    Some(match c {
        ImeCommand::SetComposing { text, segment_lengths, focused, cursor } => vec![
            "compose".into(),
            java_str(text),
            cursor.to_string(),
            focused.to_string(),
            segment_lengths.iter().map(i32::to_string).collect::<Vec<_>>().join(","),
        ],
        ImeCommand::Commit(t) => vec!["commit".into(), java_str(t)],
        ImeCommand::ModeChanged(on) => vec!["mode".into(), if *on { "1" } else { "0" }.into()],
        ImeCommand::ReplaceBeforeCursor { expected, typed, replacement } => {
            vec!["replace".into(), java_str(expected), java_str(&[*typed]), java_str(replacement)]
        }
        // 候補の窓は DLL が描く。選んでいる位置・数・候補と説明（説明がなければ空）を並べる
        ImeCommand::ShowCandidates { candidates, selected, labels, .. } => {
            let mut v = vec!["cands".to_string(), selected.to_string(), candidates.len().to_string()];
            for (i, cand) in candidates.iter().enumerate() {
                v.push(java_str(cand));
                v.push(labels.get(i).and_then(|l| l.as_deref()).map(java_str).unwrap_or_default());
            }
            v
        }
        ImeCommand::HideCandidates => vec!["hidecands".into()],
        ImeCommand::RequestRerank { .. } | ImeCommand::RequestPredictionRank { .. } => return None,
    })
}

impl Deliver for Host {
    fn reranked(&self, id: i64, ranked: Vec<U16String>) {
        self.deliver_reranked(id, ranked);
    }
    fn predictions(&self, id: i64, ranked: Vec<U16String>) {
        self.deliver_predictions(id, ranked);
    }
}

impl Drop for Host {
    /// 閉じた印と cancel だけ（待たない。作業のスレッドの上で落ちても自分を待たない。R7）
    fn drop(&mut self) {
        self.env.jobs.shutdown();
    }
}

fn jiff_utc() -> kanade_log::TimeZone {
    kanade_log::TimeZone::UTC
}
