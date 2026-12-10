//! 録音キーの押し方と、音声入力の回（Kotlin の `desktop/VoiceSession.kt` の写し。SPEC 8-3・8-11・8-13・8-15）。
//! 長押し（[`TAP_MS`] 以上）は押している間だけ録音して、離したらまとめて文字にする。短く押すと聞き続けるモード:
//! 黙るたびにそこまでを文字にして入れ、もう一度押す・Esc・入力欄の移動・話さないままの時間切れ・「止めて」で終える。
//!
//! どのメソッドも host の錠の中で呼ぶ（host は `&mut H: VoiceHost` を渡す）。録音・認識・予約の結果は、
//! Kotlin のように呼び返しで受けず、[`VoiceEvent`] として後から [`VoiceSession::event`] に入れる（Rust の錠は再入しない）。
//! Kotlin のクロージャが握っていた値（長押しの宛先・区切りの番号・予約の回）は表で持つ（設計 2 章）

use crate::commands::VoiceCommand;
use crate::earcon::Kind;
use crate::segmenter::{ContinuousSegmenter, SegEvent};
use kanade_engine::{ImeCommand, MAX_CONTEXT};
use kanade_text::{u16s, U16String};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// これより短く押して離したら聞き続けるモード（Android 版・macOS 版と同じ）
pub const TAP_MS: i64 = 300;
/// 認識に渡す音の標本化周波数（Kotlin の `WhisperModel.SAMPLE_RATE`）
pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    Pressed,
    Hold,
    Listen,
}

/// 録音と認識（Kotlin の `VoiceService`）。**host の錠の中で呼ばれる**: 待たない（channel に積むか短い錠だけ）、host を呼び返さない。
/// 結果は必ず [`VoiceEvent`] として後から host へ入れる（設計 6 章 V1）
pub trait VoiceService: Send {
    /// 録音を始める。塊・途中の文字は `rec` を付けて [`VoiceEvent::Audio`]・[`VoiceEvent::Partial`] で返す。開けなければ false
    fn start(&mut self, english: bool, rec: u32) -> bool;
    /// 録音を終えてまとめて文字にする。結果は [`VoiceEvent::HoldText`]（`rec` は start のときの番号）
    fn stop(&mut self, rec: u32);
    /// 録音を捨てる
    fn cancel(&mut self);
    /// 聞き続けるモードの録音を止める（ためた音は捨てる）
    fn halt(&mut self);
    /// 録音の側にためる音を、後ろの `keep` 標本だけにする（途中の文字を今の区切りだけで作る）
    fn trim(&mut self, keep: usize);
    /// ひと区切りを文字にする。結果は [`VoiceEvent::Segment`]
    fn recognize(&mut self, seq: u32, pcm: Vec<f32>, english: bool);
    /// 入力の記録に書くモデルの名前
    fn model_name(&self, english: bool) -> String;
}

/// 予約（長押しの合図）。起きたら [`VoiceEvent::Timer`]。**host の錠の中で呼ばれる**ので待たない
pub trait Scheduler: Send {
    fn schedule(&mut self, ms: i64, token: u64);
    /// まだ起きていなければ消す（起きた後・知らない番号なら何もしない）
    fn cancel(&mut self, token: u64);
}

/// 裏のスレッドから host へ入れる出来事
#[derive(Clone, Debug, PartialEq)]
pub enum VoiceEvent {
    Audio { rec: u32, chunk: Vec<f32> },
    Partial { rec: u32, text: String },
    HoldText { rec: u32, text: Option<String> },
    Segment { seq: u32, text: Option<String> },
    Timer { token: u64 },
    /// 録音の途中で機器が消えて録音が閉じた（Kotlin には無い。表示を録音していない状態に戻す）
    Lost { rec: u32 },
}

/// VoiceSession が host に頼むこと（Kotlin の `host.*`・`engine.*` の呼び出しに 1 つずつ対応）。host の錠の中で呼ばれる
pub trait VoiceHost {
    type Client: Clone;
    /// 同じつなぎか（Kotlin の `===`）
    fn same(&self, a: &Self::Client, b: &Self::Client) -> bool;
    /// このつなぎを入力の相手にする（別のつなぎで打っている途中なら捨てる）
    fn activate(&mut self, c: &Self::Client);
    /// 声の結果などを `target` へ入れる前に、打っている途中の文字を打っていた欄に確定する（SPEC 8-19。Kotlin の `host.commitTyping`）。
    /// `target` の欄の分は命令で返し、ほかのつなぎの欄の分はそのつなぎへ送る
    fn commit_typing(&mut self, target: &Self::Client) -> Vec<ImeCommand>;
    fn is_composing(&self) -> bool;
    fn left_context(&self) -> U16String;
    fn set_left_context(&mut self, left: U16String);
    fn log_voice(&mut self, mode: &str, model: &str, text: &str, audio_ms: i64);
    fn log_voice_command(&mut self, cmd: &str);
    /// 命令を id 0 で送る（Kotlin の `target.send(host.replyLines(commands))`）
    fn send(&mut self, c: &Self::Client, commands: Vec<ImeCommand>);
    /// 声のコマンドの実行をフロントへ頼む（`voiceaction <kind> [text]` と `done`）
    fn send_action(&mut self, c: &Self::Client, kind: &str, text: Option<&str>);
    /// 今の入力の相手へ表示を出す（`None` なら消す。`ms` が 0 なら消すまで）
    fn indicate(&mut self, text: Option<&str>, ms: i32);
    /// fcitx5・macOS のつなぎへ様子（off・hold・listen）を知らせる
    fn publish_state(&mut self, state: &str);
    fn earcon(&mut self, kind: Kind);
    /// engine.log へ 1 行
    fn log(&mut self, line: &str);
    /// 音声の時計（ms。単調）
    fn now_ms(&self) -> i64;
}

struct Hold<C> {
    english: bool,
    target: Option<C>,
}

struct Seg {
    generation: u32,
    fallback: Option<String>,
    candidate: bool,
    audio_ms: i64,
}

struct Done {
    generation: u32,
    text: Option<String>,
    fallback: Option<String>,
    candidate: bool,
    audio_ms: i64,
}

pub struct VoiceSession<C> {
    service: Box<dyn VoiceService>,
    scheduler: Box<dyn Scheduler>,
    state: State,
    /// 声のコマンドを受け取る（設定の voice_commands）
    pub commands_enabled: bool,
    /// 聞き続けるモードで、これだけ話さなければ終える（秒。0 なら終えない。設定の continuous_idle_seconds）
    pub idle_seconds: i32,
    /// 画面の文を英語にする（Kotlin の `Ui.english`）
    pub ui_english: bool,
    /// 録音を始めたときの相手（文字を入れる先）
    client: Option<C>,
    english: bool,
    /// 録音の回の番号（前の回の録音・途中の文字が遅れて届いたら捨てる）
    recording: u32,
    down_at: i64,
    /// 聞き続けるモードをもう一度押して終えたあと、その押しの離しは見ない
    ignore_up: bool,
    /// 最後に入れた長押しの合図の予約（Kotlin の `cancelHoldCue`。起きた後も残し、消すのは何度でも呼ぶ）
    hold_cue: Option<u64>,
    /// 起きていない予約 → その時の録音の回
    cues: HashMap<u64, u32>,
    next_token: u64,
    segmenter: Option<ContinuousSegmenter>,
    /// 話している途中の文字（確定の文が作れなかったときに使う）
    partial: Option<String>,
    /// この聞き続けるモードで文字が入ったか（終わりの音を選ぶ）
    got_text: bool,
    /// 捨てる回の番号。Esc・入力欄の移動で終えたら進め、それより前の区切りの結果は入れない
    generation: u32,
    next_seq: u32,
    next_deliver: u32,
    /// 認識に回して答えを待つ区切り
    segs: HashMap<u32, Seg>,
    /// 答えが届いて、前の区切りを待っているもの
    results: BTreeMap<u32, Done>,
    /// 長押しの結果を待つ回（blur・切断・世代で捨てない。Kotlin のクロージャと同じ）
    holds: HashMap<u32, Hold<C>>,
    /// Kanade で打っている途中に届いて、まだ入れられない文
    pending: String,
    /// 直前に音声で入れた文（「取り消して」で消す）
    last_voice: Option<String>,
    /// 聞き続けるモードで区切っている録音の回（錠の外から見る。0 なら区切らない。Kotlin の `@Volatile listening`）
    listening: Arc<AtomicU32>,
}

impl<C: Clone> VoiceSession<C> {
    /// `listening` は host が錠の外で `Audio` を捨てるのに使う（共有する）
    pub fn new(service: Box<dyn VoiceService>, scheduler: Box<dyn Scheduler>, listening: Arc<AtomicU32>) -> Self {
        listening.store(0, Ordering::SeqCst);
        VoiceSession {
            service,
            scheduler,
            state: State::Off,
            commands_enabled: true,
            idle_seconds: 60,
            ui_english: false,
            client: None,
            english: false,
            recording: 0,
            down_at: 0,
            ignore_up: false,
            hold_cue: None,
            cues: HashMap::new(),
            next_token: 0,
            segmenter: None,
            partial: None,
            got_text: false,
            generation: 0,
            next_seq: 0,
            next_deliver: 0,
            segs: HashMap::new(),
            results: BTreeMap::new(),
            holds: HashMap::new(),
            pending: String::new(),
            last_voice: None,
            listening,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn active(&self) -> bool {
        self.state != State::Off
    }

    /// 画面に出す文（resources/strings/engine。言語は `ui_english`）
    fn t(&self, key: &str) -> String {
        kanade_strings::text(self.ui_english, key, &[])
    }

    // ---- 押し方 ----

    /// 録音キーを押した。打っている途中の文字を確定する命令を返す（マイクが使えなくても確定はする）
    pub fn down<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C, english: bool) -> Vec<ImeCommand> {
        match self.state {
            State::Listen => {
                let m = self.t("voice.stopped");
                self.stop_listening(h, true, Some(&m));
                self.ignore_up = true;
                return Vec::new();
            }
            State::Pressed | State::Hold => return Vec::new(),
            State::Off => {}
        }
        self.ignore_up = false;
        let (commands, started) = self.begin(h, c, english);
        if !started {
            return commands;
        }
        self.state = State::Pressed;
        // マイクを開くのに時間がかかることがあるので、短く押したかは録音が始まってから数える
        self.down_at = h.now_ms();
        self.next_token += 1;
        let token = self.next_token;
        self.cues.insert(token, self.recording);
        self.hold_cue = Some(token);
        self.scheduler.schedule(TAP_MS, token);
        commands
    }

    /// 録音キーを離した
    pub fn up<H: VoiceHost<Client = C>>(&mut self, h: &mut H) {
        if self.ignore_up {
            self.ignore_up = false;
            return;
        }
        if matches!(self.state, State::Pressed | State::Hold) {
            h.log(&format!("voice: up {}ms after start", h.now_ms() - self.down_at));
        }
        match self.state {
            State::Pressed => {
                if h.now_ms() - self.down_at < TAP_MS {
                    self.start_listening(h)
                } else {
                    self.stop_hold(h)
                }
            }
            State::Hold => self.stop_hold(h),
            _ => {}
        }
    }

    /// 押すたびに始める・終えるキー（Linux・macOS の Control+Alt+Space）: 聞き続けるモードの入り・切り
    pub fn toggle<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C, english: bool) -> Vec<ImeCommand> {
        match self.state {
            State::Off => {
                let (commands, started) = self.begin(h, c, english);
                if started {
                    self.start_listening(h);
                }
                commands
            }
            State::Listen => {
                let m = self.t("voice.stopped");
                self.stop_listening(h, true, Some(&m));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Esc（録音中・聞き続けるモード中）: 話している途中の音声を捨てて終える。何もしなかったら false。
    /// 聞き続けるモードで Kanade で打っている途中なら、Esc は入力中の文字のためのもの（聞き続けるモードは続ける）なので false
    pub fn cancel<H: VoiceHost<Client = C>>(&mut self, h: &mut H, quiet: bool) -> bool {
        match self.state {
            State::Off => false,
            State::Listen => {
                if h.is_composing() {
                    false
                } else {
                    let m = self.t("voice.canceled");
                    self.stop_listening(h, false, Some(&m));
                    true
                }
            }
            State::Pressed | State::Hold => {
                self.cancel_hold(h, quiet);
                true
            }
        }
    }

    /// 入力欄が替わった: 聞き続けるモードを終える（話している途中の音声と、認識中の結果は捨てる）
    pub fn blur<H: VoiceHost<Client = C>>(&mut self, h: &mut H) {
        if self.state == State::Listen {
            self.stop_listening(h, false, None);
        } else if self.state == State::Off && (self.next_deliver < self.next_seq || !self.pending.is_empty()) {
            // 終えた直後に移った: まだ届いていない区切りの結果を、新しい入力欄に入れない
            self.generation += 1;
            self.pending.clear();
        }
    }

    /// つなぎが切れた（アプリを閉じた・落ちた）: その相手のための録音を止める
    pub fn disconnected<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C) {
        match &self.client {
            Some(mine) if h.same(c, mine) => {}
            _ => return,
        }
        match self.state {
            State::Listen => self.stop_listening(h, false, None),
            State::Pressed | State::Hold => self.cancel_hold(h, true),
            State::Off => {}
        }
        self.generation += 1;
        self.pending.clear();
        self.client = None;
    }

    // ---- 古いフロント（voice start/cue/stop） ----

    /// 押している間の録音を始める（押し方はフロントが決める）。`cue` は始めの音（hold・tap・none）
    pub fn legacy_start<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C, english: bool, cue: &str) -> Vec<ImeCommand> {
        if self.state != State::Off {
            return Vec::new();
        }
        let (commands, started) = self.begin(h, c, english);
        if !started {
            return commands;
        }
        self.state = State::Hold;
        h.indicate(Some(self.mic_label()), 0);
        match cue {
            "tap" => h.earcon(Kind::StartTap),
            "none" => {}
            _ => h.earcon(Kind::StartHold),
        }
        commands
    }

    pub fn legacy_cue<H: VoiceHost<Client = C>>(&mut self, h: &mut H, tap: bool) {
        if self.state != State::Off {
            h.earcon(if tap { Kind::StartTap } else { Kind::StartHold });
        }
    }

    pub fn legacy_stop<H: VoiceHost<Client = C>>(&mut self, h: &mut H) {
        if matches!(self.state, State::Pressed | State::Hold) {
            self.stop_hold(h);
        }
    }

    // ---- 裏から届く出来事 ----

    /// 裏のスレッド・予約から届いた出来事（Kotlin でそれぞれのクロージャが `synchronized(lock)` の中で行っていたこと）
    pub fn event<H: VoiceHost<Client = C>>(&mut self, h: &mut H, ev: VoiceEvent) {
        match ev {
            VoiceEvent::Audio { rec, chunk } => self.on_audio(h, rec, &chunk),
            VoiceEvent::Partial { rec, text } => self.on_partial(h, rec, text),
            VoiceEvent::HoldText { rec, text } => self.on_hold_text(h, rec, text),
            VoiceEvent::Segment { seq, text } => self.on_segment(h, seq, text),
            VoiceEvent::Timer { token } => self.on_timer(h, token),
            VoiceEvent::Lost { rec } => self.on_lost(h, rec),
        }
    }

    /// 聞き続けるモードで区切っている録音の回（錠の外で読む。0 なら区切らない）
    pub fn listening(&self) -> &Arc<AtomicU32> {
        &self.listening
    }

    fn on_timer<H: VoiceHost<Client = C>>(&mut self, h: &mut H, token: u64) {
        let Some(id) = self.cues.remove(&token) else { return };
        if self.recording == id && self.state == State::Pressed {
            self.state = State::Hold;
            h.earcon(Kind::StartHold);
            h.indicate(Some(self.mic_label()), 0);
        }
    }

    // ---- 録音 ----

    /// 録音を始める（打っている途中の文字は確定する。その命令と、録音を始められたか）
    fn begin<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C, english: bool) -> (Vec<ImeCommand>, bool) {
        h.activate(c);
        let commands = h.commit_typing(c);
        self.recording += 1;
        let started = self.service.start(english, self.recording);
        if !started {
            h.indicate(Some(&self.t("voice.mic_unavailable")), 2000);
            // フロントは押したときに録音中と思っているので、戻す
            h.publish_state("off");
            return (commands, false);
        }
        self.client = Some(c.clone());
        self.english = english;
        self.partial = None;
        // 「🎤」は押し方が決まってから出す（Windows の DLL は最初の表示の窓を作るのに 0.3 秒ほどかかり、そのあいだ離したキーが届かず、短く押したのに長押しになるため）
        h.publish_state("hold");
        (commands, true)
    }

    fn on_partial<H: VoiceHost<Client = C>>(&mut self, h: &mut H, id: u32, text: String) {
        if id != self.recording {
            return;
        }
        match self.state {
            State::Hold => h.indicate(Some(&format!("🎤 {text}")), 0),
            State::Listen => {
                if self.segmenter.as_ref().is_some_and(|s| s.in_speech()) {
                    h.indicate(Some(&format!("🎤 {text}")), 0);
                    self.partial = Some(text);
                }
            }
            State::Pressed | State::Off => {}
        }
    }

    fn on_audio<H: VoiceHost<Client = C>>(&mut self, h: &mut H, id: u32, chunk: &[f32]) {
        if id != self.recording || self.state != State::Listen {
            return;
        }
        let Some(seg) = self.segmenter.as_mut() else { return };
        for event in seg.feed(chunk) {
            match event {
                SegEvent::Start => self.partial = None,
                SegEvent::Segment(pcm) => {
                    self.submit(pcm);
                    if self.state == State::Listen {
                        let m = self.listening_label();
                        h.indicate(Some(&m), 0);
                    }
                }
                SegEvent::Idle => {
                    let m = self.t("voice.stopped_no_speech");
                    self.stop_listening(h, true, Some(&m));
                }
            }
            if self.state != State::Listen || id != self.recording {
                return;
            }
        }
        // 録音の側にためる音も、区切りの判定と同じだけにする（話している途中の文字を今の区切りだけで作る）
        let keep = self.segmenter.as_ref().map_or(0, |s| s.buffered_samples());
        self.service.trim(keep);
    }

    fn cancel_cue(&mut self) {
        if let Some(token) = self.hold_cue {
            if self.cues.remove(&token).is_some() {
                self.scheduler.cancel(token);
            }
        }
    }

    fn stop_hold<H: VoiceHost<Client = C>>(&mut self, h: &mut H) {
        self.cancel_cue();
        self.state = State::Off;
        h.publish_state("off");
        h.indicate(Some(&self.t("voice.recognizing")), 0);
        self.holds.insert(self.recording, Hold { english: self.english, target: self.client.clone() });
        self.service.stop(self.recording);
    }

    /// 長押しの結果（Kotlin の `voice.stop { text -> … }`）。`down_at` は届いた時の値を使う（Kotlin のくせ。判断 (c)）
    fn on_hold_text<H: VoiceHost<Client = C>>(&mut self, h: &mut H, rec: u32, text: Option<String>) {
        let Some(hold) = self.holds.remove(&rec) else { return };
        h.indicate(None, 0);
        // 認識が終わった合図: 文字が入るなら上がる1音、入らなければ下がる2音
        let empty = text.as_deref().map_or(true, str::is_empty);
        h.earcon(if empty { Kind::DoneEmpty } else { Kind::DoneText });
        let (Some(text), Some(target)) = (text.filter(|t| !t.is_empty()), hold.target) else { return };
        // 認識しているあいだに打ち始めていたら、その文字を先に確定する
        let mut commands = h.commit_typing(&target);
        commands.push(ImeCommand::Commit(u16s(&text)));
        let model = self.service.model_name(hold.english);
        let ms = h.now_ms() - self.down_at;
        h.log_voice("hold", &model, &text, ms);
        if !hold.english {
            add_context(h, &text);
        }
        self.last_voice = Some(text);
        h.send(&target, commands);
    }

    /// 録音の機器が消えて録音が閉じた。今の回なら、状態を録音していない状態に戻して知らせる
    /// （押している間は録った分を捨てる。聞き続けるモードは、ためた音まで文字にして止める）
    fn on_lost<H: VoiceHost<Client = C>>(&mut self, h: &mut H, rec: u32) {
        if rec != self.recording {
            return;
        }
        let m = self.t("voice.mic_lost");
        match self.state {
            State::Listen => self.stop_listening(h, true, Some(&m)),
            State::Pressed | State::Hold => {
                self.cancel_cue();
                self.state = State::Off;
                h.publish_state("off");
                h.earcon(Kind::DoneEmpty);
                h.indicate(Some(&m), 1500);
            }
            State::Off => {}
        }
    }

    /// 押している間の録音を捨てる（`quiet` なら録音キーをすぐ離した押し間違いで、何も出さない）
    fn cancel_hold<H: VoiceHost<Client = C>>(&mut self, h: &mut H, quiet: bool) {
        self.cancel_cue();
        self.state = State::Off;
        h.publish_state("off");
        self.service.cancel();
        if !quiet {
            h.earcon(Kind::DoneEmpty);
        }
        if quiet {
            h.indicate(None, 0)
        } else {
            h.indicate(Some(&self.t("voice.canceled")), 1000)
        }
    }

    // ---- 聞き続けるモード ----

    fn listening_label(&self) -> String {
        self.t("voice.listening")
    }

    fn mic_label(&self) -> &'static str {
        if self.english {
            "🎤 EN"
        } else {
            "🎤"
        }
    }

    fn start_listening<H: VoiceHost<Client = C>>(&mut self, h: &mut H) {
        self.cancel_cue();
        self.state = State::Listen;
        self.listening.store(self.recording, Ordering::SeqCst);
        h.earcon(Kind::StartTap);
        // 押しているあいだに録った音は捨てて、ここから区切る
        self.service.trim(0);
        self.segmenter = Some(ContinuousSegmenter::new(SAMPLE_RATE, self.idle_seconds as i64 * 1000));
        self.partial = None;
        self.got_text = false;
        h.publish_state("listen");
        h.indicate(Some(&self.listening_label()), 0);
    }

    /// 聞き続けるモードを終える。`keep` なら話している途中の音声を文字にして入れる。
    /// `keep` でなければ（Esc・入力欄の移動）、話している途中の音声と、まだ届いていない認識の結果を捨てる
    fn stop_listening<H: VoiceHost<Client = C>>(&mut self, h: &mut H, keep: bool, message: Option<&str>) {
        if self.state != State::Listen {
            return;
        }
        self.state = State::Off;
        self.listening.store(0, Ordering::SeqCst);
        self.recording += 1;
        let pcm = self.segmenter.take().and_then(|mut s| s.flush());
        self.service.halt();
        // 終わりの合図: このモードで文字が入ったなら上がる1音、入らなければ下がる2音（取り消しは入らなかった扱い）
        h.earcon(if self.got_text && keep { Kind::DoneText } else { Kind::DoneEmpty });
        h.publish_state("off");
        if keep {
            if let Some(pcm) = pcm {
                self.submit(pcm);
            }
        } else {
            self.generation += 1;
            self.pending.clear();
            self.partial = None;
        }
        match message {
            Some(m) => h.indicate(Some(m), 1200),
            None => h.indicate(None, 0),
        }
    }

    /// ひと区切りを認識に回す。結果は話した順に [`Self::deliver`] する
    fn submit(&mut self, pcm: Vec<f32>) {
        let seq = self.next_seq;
        self.next_seq += 1;
        let candidate = self.commands_enabled && !self.english && VoiceCommand::is_candidate(&pcm, SAMPLE_RATE);
        let audio_ms = pcm.len() as i64 * 1000 / SAMPLE_RATE as i64;
        self.segs.insert(seq, Seg { generation: self.generation, fallback: self.partial.take(), candidate, audio_ms });
        self.service.recognize(seq, pcm, self.english);
    }

    fn on_segment<H: VoiceHost<Client = C>>(&mut self, h: &mut H, seq: u32, text: Option<String>) {
        let Some(s) = self.segs.remove(&seq) else { return };
        self.results.insert(
            seq,
            Done { generation: s.generation, text, fallback: s.fallback, candidate: s.candidate, audio_ms: s.audio_ms },
        );
        while let Some(entry) = self.results.first_entry() {
            if *entry.key() != self.next_deliver {
                break;
            }
            let r = entry.remove();
            self.next_deliver += 1;
            if r.generation == self.generation {
                self.deliver(h, r);
            }
        }
    }

    fn deliver<H: VoiceHost<Client = C>>(&mut self, h: &mut H, r: Done) {
        let command = if r.candidate { r.text.as_deref().and_then(VoiceCommand::matching) } else { None };
        if let Some(c) = command {
            self.run_command(h, c);
            return;
        }
        // 確定の文が作れなければ、話している途中に出していた文を使う
        let Some(text) = r.text.or(r.fallback).filter(|t| !t.is_empty()) else { return };
        self.got_text = true;
        self.last_voice = Some(text.clone());
        let model = self.service.model_name(self.english);
        h.log_voice("listen", &model, &text, r.audio_ms);
        // 打っている途中の文字を上書きしないよう、それが確定するまで待つ（前に待たせた文があれば、その後ろに並べる）
        self.pending.push_str(&text);
        let Some(target) = self.client.clone() else { return };
        let commands = self.flush_pending(h, &target);
        if !commands.is_empty() {
            h.send(&target, commands);
        }
    }

    /// キー・候補のクリックを処理したあと: 打っている途中でなくなったら、待たせていた文を入れる命令
    pub fn flush_pending<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: &C) -> Vec<ImeCommand> {
        if self.pending.is_empty() || h.is_composing() {
            return Vec::new();
        }
        match &self.client {
            Some(mine) if h.same(c, mine) => {}
            _ => return Vec::new(),
        }
        let text = std::mem::take(&mut self.pending);
        if !self.english {
            add_context(h, &text);
        }
        vec![ImeCommand::Commit(u16s(&text))]
    }

    fn run_command<H: VoiceHost<Client = C>>(&mut self, h: &mut H, c: VoiceCommand) {
        let label = match c {
            VoiceCommand::Send => self.t("voice.command.send"),
            VoiceCommand::Next => self.t("voice.command.next"),
            VoiceCommand::Stop => self.t("voice.command.stop"),
            VoiceCommand::Undo => self.t("voice.command.undo"),
            VoiceCommand::Clear => self.t("voice.command.clear"),
        };
        h.log_voice_command(&c.name().to_lowercase());
        h.indicate(Some(&kanade_strings::text(self.ui_english, "voice.command", &[("command", &label)])), 1500);
        h.log(&format!("voice: command {}", c.name()));
        match c {
            VoiceCommand::Send => {
                // 打っている途中の文字と、待たせていた文を先に入れてから送る
                if let Some(target) = self.client.clone() {
                    let mut commands = h.commit_typing(&target);
                    commands.extend(self.flush_pending(h, &target));
                    if !commands.is_empty() {
                        h.send(&target, commands);
                    }
                }
                self.action(h, "send", None);
            }
            VoiceCommand::Next => self.action(h, "next", None),
            VoiceCommand::Clear => {
                self.last_voice = None;
                self.pending.clear();
                h.set_left_context(Vec::new());
                self.action(h, "clear", None);
            }
            VoiceCommand::Undo => {
                let Some(text) = self.last_voice.take() else {
                    h.log("voice: nothing to undo");
                    return;
                };
                h.log(&format!(
                    "voice: undo {} chars (pending {})",
                    text.encode_utf16().count(),
                    self.pending.encode_utf16().count()
                ));
                if self.pending.ends_with(text.as_str()) {
                    let n = self.pending.len() - text.len();
                    self.pending.truncate(n);
                } else {
                    let mut left = h.left_context();
                    let t = u16s(&text);
                    if left.ends_with(&t) {
                        left.truncate(left.len() - t.len());
                    }
                    h.set_left_context(left);
                    self.action(h, "undo", Some(&text));
                }
            }
            VoiceCommand::Stop => {
                let m = self.t("voice.stopped");
                self.stop_listening(h, true, Some(&m));
            }
        }
    }

    /// 声のコマンドの実行をフロントへ頼む（voiceaction <send|next|clear|undo> [消す文]）
    fn action<H: VoiceHost<Client = C>>(&mut self, h: &mut H, kind: &str, text: Option<&str>) {
        match self.client.clone() {
            Some(target) => h.send_action(&target, kind, text),
            None => h.log(&format!("voice: no client for {kind}")),
        }
    }
}

/// 音声で入れた文を左の文脈に足す（UTF-16 の単位で後ろ [`MAX_CONTEXT`] だけ。Kotlin の `takeLast`）
fn add_context<H: VoiceHost>(h: &mut H, text: &str) {
    let mut left = h.left_context();
    left.extend(u16s(text));
    let cut = left.len().saturating_sub(MAX_CONTEXT);
    h.set_left_context(left[cut..].to_vec());
}
