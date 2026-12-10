//! 録音キーの押し方（長押し・短押し）と聞き続けるモード（SPEC 8-3・8-11・8-13・8-15）。Kotlin の `VoiceSessionTest` 17 本の写し。
//! Kotlin の偽物はその場で答える（`autoAnswer`）が、Rust の錠は再入しないので、偽物は答えを溜め、試験が呼ぶたびに
//! [`T::pump`] が `Host::voice_event` で届ける（届く順は Kotlin と同じ: 呼んだ直後・次の塊の前）

use kanade_dict::EmojiShortcodes;
use kanade_engine::{Engine, EngineSettings};
use kanade_host::protocol;
use kanade_host::{Client, Host};
use kanade_voice::earcon::Kind;
use kanade_voice::{Scheduler, VoiceEvent, VoiceService};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const RATE: usize = 16_000;

/// 偽の DLL・アドオン（Kotlin の `FakeDll` のうち、文の置き場と音声の行の分だけ）
#[derive(Default)]
struct Doc {
    document: String,
    composition: String,
    voice_state: String,
    received: Vec<Vec<String>>,
    /// キーの返事（`done <id> <使ったか>`。id 0 のものは除く）
    key_dones: Vec<String>,
}

struct Dll {
    id: u32,
    doc: Mutex<Doc>,
}

impl Client for Dll {
    fn id(&self) -> u32 {
        self.id
    }
    fn send(&self, lines: Vec<String>) {
        let mut d = self.doc.lock().unwrap();
        for l in lines {
            let f = protocol::decode(&l);
            if f[0] == "done" && f[1] != "0" {
                d.key_dones.push(l.clone());
            }
            if f[0] != "c" {
                continue;
            }
            let c: Vec<String> = f[2..].to_vec();
            match c[0].as_str() {
                "compose" => d.composition = c[1].clone(),
                "commit" => {
                    d.composition.clear();
                    d.document.push_str(&c[1]);
                }
                "voiceaction" => match c[1].as_str() {
                    "send" => d.document.push('\n'),
                    "clear" => d.document.clear(),
                    "undo" if d.document.ends_with(c[2].as_str()) => {
                        let n = d.document.len() - c[2].len();
                        d.document.truncate(n);
                    }
                    _ => {}
                },
                "voicestate" => d.voice_state = c[1].clone(),
                _ => {}
            }
            d.received.push(c);
        }
    }
}

impl Dll {
    fn text(&self) -> String {
        let d = self.doc.lock().unwrap();
        if d.composition.is_empty() {
            d.document.clone()
        } else {
            format!("{}[{}]", d.document, d.composition)
        }
    }
    fn document(&self) -> String {
        self.doc.lock().unwrap().document.clone()
    }
    fn state(&self) -> String {
        self.doc.lock().unwrap().voice_state.clone()
    }
}

/// 試験用の音声入力。区切りの認識は音の大きさで決まった文を返す
/// （0.2 → こんにちは。 0.3 → 元気です。 0.25 → 送って 0.35 → 取り消して 0.4 → 止めて 0.45 → 全部消して）
#[derive(Default)]
struct Fake {
    broken: bool,
    recording: bool,
    rec: u32,
    halted: u32,
    canceled: u32,
    trimmed_to: Option<usize>,
    /// false なら認識の結果を `waiting` にためて、試験が好きな順に返す
    manual: bool,
    waiting: Vec<(u32, Option<String>)>,
    /// 届ける答え（その場で答える代わり）
    queue: Vec<VoiceEvent>,
    timers: Vec<(i64, u64)>,
}

struct Svc(Arc<Mutex<Fake>>);

fn text_of(pcm: &[f32]) -> Option<String> {
    let loud = (pcm.iter().fold(0f32, |m, v| m.max(v.abs())) * 100.0 + 0.5) as i32;
    Some(
        match loud {
            20 => "こんにちは。",
            30 => "元気です。",
            25 => "送って",
            35 => "取り消して",
            40 => "止めて",
            45 => "全部消して",
            _ => return None,
        }
        .to_string(),
    )
}

impl VoiceService for Svc {
    fn start(&mut self, _english: bool, rec: u32) -> bool {
        let mut f = self.0.lock().unwrap();
        if f.broken {
            return false;
        }
        f.recording = true;
        f.rec = rec;
        true
    }
    fn stop(&mut self, rec: u32) {
        let mut f = self.0.lock().unwrap();
        f.recording = false;
        let text = if f.broken { None } else { Some("長押しの文。".to_string()) };
        f.queue.push(VoiceEvent::HoldText { rec, text });
    }
    fn cancel(&mut self) {
        let mut f = self.0.lock().unwrap();
        f.recording = false;
        f.canceled += 1;
    }
    fn halt(&mut self) {
        let mut f = self.0.lock().unwrap();
        f.recording = false;
        f.halted += 1;
    }
    fn trim(&mut self, keep: usize) {
        self.0.lock().unwrap().trimmed_to = Some(keep);
    }
    fn recognize(&mut self, seq: u32, pcm: Vec<f32>, _english: bool) {
        let mut f = self.0.lock().unwrap();
        let text = text_of(&pcm);
        if f.manual {
            f.waiting.push((seq, text));
        } else {
            f.queue.push(VoiceEvent::Segment { seq, text });
        }
    }
    fn model_name(&self, _english: bool) -> String {
        "fake".into()
    }
}

struct Sched(Arc<Mutex<Fake>>, Arc<AtomicI64>);

impl Scheduler for Sched {
    fn schedule(&mut self, ms: i64, token: u64) {
        let due = self.1.load(Ordering::SeqCst) + ms;
        self.0.lock().unwrap().timers.push((due, token));
    }
    fn cancel(&mut self, token: u64) {
        self.0.lock().unwrap().timers.retain(|t| t.1 != token);
    }
}

struct T {
    host: Host,
    fake: Arc<Mutex<Fake>>,
    now: Arc<AtomicI64>,
    earcons: Arc<Mutex<Vec<Kind>>>,
}

fn sound(ms: usize, amp: f32) -> Vec<f32> {
    let n = RATE * ms / 1000;
    let mut x: u32 = ms as u32 | 1;
    (0..n)
        .map(|i| {
            if amp == 0.0 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                ((x as f32 / u32::MAX as f32) - 0.5) * 0.004
            } else {
                amp * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / RATE as f32).sin()
            }
        })
        .collect()
}

/// 前後に間を置いた、ひと区切りの話
fn utterance(amp: f32, ms: usize) -> Vec<f32> {
    [sound(500, 0.0), sound(ms, amp), sound(1000, 0.0)].concat()
}

impl T {
    fn new() -> T {
        T::with(false)
    }

    fn with(broken: bool) -> T {
        let now = Arc::new(AtomicI64::new(0));
        let n = now.clone();
        let host = Host::with_clock(
            Engine::new(EngineSettings::default(), None, EmojiShortcodes::default_table()),
            Arc::new(move || n.load(Ordering::SeqCst)),
        );
        let fake = Arc::new(Mutex::new(Fake { broken, ..Fake::default() }));
        host.set_voice(Box::new(Svc(fake.clone())), Box::new(Sched(fake.clone(), now.clone())));
        let earcons: Arc<Mutex<Vec<Kind>>> = Arc::default();
        let e = earcons.clone();
        host.set_earcon_sink(Some(Arc::new(move |k| e.lock().unwrap().push(k))));
        T { host, fake, now, earcons }
    }

    /// 溜まった答えを届ける（届けた先でまた答えが出れば、それも）
    fn pump(&self) {
        loop {
            let q = std::mem::take(&mut self.fake.lock().unwrap().queue);
            if q.is_empty() {
                return;
            }
            for ev in q {
                self.host.voice_event(ev);
            }
        }
    }

    fn dll(&self, id: u32, kind: &str) -> Arc<Dll> {
        let d = Arc::new(Dll { id, doc: Mutex::new(Doc::default()) });
        self.send(&d, &["hello", "1", "1234", kind]);
        self.send(&d, &["focus", "1"]);
        d
    }

    fn fcitx(&self) -> Arc<Dll> {
        self.dll(1, "fcitx5")
    }

    fn send(&self, d: &Arc<Dll>, fields: &[&str]) {
        let c: Arc<dyn Client> = d.clone();
        self.host.on_line(&c, &protocol::encode(fields));
        self.pump();
    }

    fn key(&self, d: &Arc<Dll>, down: bool, vk: i32, ch: i32) {
        let (vk, ch) = (vk.to_string(), ch.to_string());
        self.send(d, &["key", "9", if down { "d" } else { "u" }, &vk, &ch, "0"]);
    }

    /// 小文字の英字・Enter・Esc を打つ
    fn typ(&self, d: &Arc<Dll>, s: &str) {
        for ch in s.chars() {
            let (vk, c) = match ch {
                '\n' => (0x0D, 13),
                '\x1b' => (0x1B, 0x1B),
                c => (c.to_ascii_uppercase() as i32, c as i32),
            };
            self.key(d, true, vk, c);
            self.key(d, false, vk, c);
        }
    }

    fn japanese(&self, d: &Arc<Dll>) {
        self.send(d, &["mode", "1"]);
    }

    fn advance(&self, ms: i64) {
        let t = self.now.fetch_add(ms, Ordering::SeqCst) + ms;
        let due: Vec<u64> = {
            let mut f = self.fake.lock().unwrap();
            let (d, keep): (Vec<_>, Vec<_>) = f.timers.iter().partition(|x| x.0 <= t);
            f.timers = keep;
            d.into_iter().map(|x| x.1).collect()
        };
        for token in due {
            self.host.voice_event(VoiceEvent::Timer { token });
        }
        self.pump();
    }

    /// 本物と同じく 100ms ずつ流す（塊ごとに答えを届ける）
    fn push(&self, pcm: &[f32]) {
        for c in pcm.chunks(1600) {
            let rec = self.fake.lock().unwrap().rec;
            self.host.voice_event(VoiceEvent::Audio { rec, chunk: c.to_vec() });
            self.pump();
        }
    }

    /// 短く押して離す（聞き続けるモードに入る・終える）
    fn tap(&self, d: &Arc<Dll>) {
        self.send(d, &["voice", "down", "ja"]);
        self.advance(100);
        self.send(d, &["voice", "up"]);
    }

    fn answer_waiting(&self, order: &[usize]) {
        let w = std::mem::take(&mut self.fake.lock().unwrap().waiting);
        for &i in order {
            let (seq, text) = w[i].clone();
            self.host.voice_event(VoiceEvent::Segment { seq, text });
        }
        self.pump();
    }

    fn last_earcon(&self) -> Option<Kind> {
        self.earcons.lock().unwrap().last().copied()
    }
}

#[test]
fn tap_listens_and_inserts_each_segment() {
    let t = T::new();
    let d = t.fcitx();
    t.tap(&d);
    assert_eq!(d.state(), "listen");
    assert_eq!(*t.earcons.lock().unwrap(), vec![Kind::StartTap]);
    t.push(&[sound(1000, 0.0), utterance(0.2, 1000)].concat());
    assert_eq!(d.text(), "こんにちは。");
    t.push(&utterance(0.3, 1000));
    assert_eq!(d.text(), "こんにちは。元気です。");
    // 話していないあいだは、録音の側にためる音も少しだけ
    assert!(t.fake.lock().unwrap().trimmed_to.is_some_and(|k| k <= RATE));
    // もう一度押すと終わる（離しは見ない）。文字が入ったので上がる音
    t.tap(&d);
    assert_eq!(d.state(), "off");
    assert_eq!(t.fake.lock().unwrap().halted, 1);
    assert_eq!(t.last_earcon(), Some(Kind::DoneText));
    assert_eq!(d.text(), "こんにちは。元気です。");
}

#[test]
fn stopping_while_speaking_keeps_the_speech() {
    let t = T::new();
    let d = t.fcitx();
    t.tap(&d);
    t.push(&[sound(500, 0.0), sound(800, 0.2)].concat());
    t.tap(&d);
    assert_eq!(d.text(), "こんにちは。");
}

#[test]
fn hold_records_until_release() {
    let t = T::new();
    let d = t.fcitx();
    t.send(&d, &["voice", "down", "ja"]);
    assert_eq!(d.state(), "hold");
    t.advance(400);
    assert_eq!(*t.earcons.lock().unwrap(), vec![Kind::StartHold]);
    t.send(&d, &["voice", "up"]);
    assert_eq!(d.text(), "長押しの文。");
    assert_eq!(d.state(), "off");
    assert_eq!(t.last_earcon(), Some(Kind::DoneText));
}

/// Windows の DLL は F12 をキーとして送ってくる。Esc もエンジンが取る
#[test]
fn windows_keys_and_escape() {
    let t = T::new();
    let d = t.dll(1, "windows");
    t.key(&d, true, 0x7B, 0);
    t.advance(100);
    t.key(&d, false, 0x7B, 0);
    t.push(&utterance(0.2, 1000));
    assert_eq!(d.text(), "こんにちは。");
    // 話している途中に Esc: 捨てて終える。Esc はアプリへ行かない
    t.push(&[sound(500, 0.0), sound(800, 0.3)].concat());
    t.typ(&d, "\x1b");
    assert_eq!(d.text(), "こんにちは。");
    assert_eq!(t.fake.lock().unwrap().halted, 1);
    assert_eq!(t.last_earcon(), Some(Kind::DoneEmpty));
    // 長押し
    t.key(&d, true, 0x7B, 0);
    t.advance(400);
    t.key(&d, false, 0x7B, 0);
    assert_eq!(d.text(), "こんにちは。長押しの文。");
}

#[test]
fn results_go_in_spoken_order() {
    let t = T::new();
    let d = t.fcitx();
    t.fake.lock().unwrap().manual = true;
    t.tap(&d);
    t.push(&[utterance(0.2, 1000), utterance(0.3, 1000)].concat());
    assert_eq!(t.fake.lock().unwrap().waiting.len(), 2);
    // 後の区切りが先に認識できても、話した順に入る
    let w = t.fake.lock().unwrap().waiting.clone();
    t.host.voice_event(VoiceEvent::Segment { seq: w[1].0, text: w[1].1.clone() });
    assert_eq!(d.text(), "");
    t.host.voice_event(VoiceEvent::Segment { seq: w[0].0, text: w[0].1.clone() });
    assert_eq!(d.text(), "こんにちは。元気です。");
}

#[test]
fn moving_to_another_field_stops_and_drops_late_results() {
    let t = T::new();
    let d = t.fcitx();
    t.fake.lock().unwrap().manual = true;
    t.tap(&d);
    t.push(&utterance(0.2, 1000));
    t.send(&d, &["voice", "blur"]);
    assert_eq!(d.state(), "off");
    t.answer_waiting(&[0]);
    assert_eq!(d.text(), "");
    // Windows の形（focus）でも終わる
    t.tap(&d);
    assert_eq!(d.state(), "listen");
    t.send(&d, &["focus", "1"]);
    assert_eq!(d.state(), "off");
}

#[test]
fn waits_while_typing_with_kanade() {
    let t = T::new();
    let d = t.fcitx();
    t.japanese(&d);
    t.tap(&d);
    t.typ(&d, "ka");
    t.push(&utterance(0.2, 1000));
    assert_eq!(d.text(), "[か]");
    t.typ(&d, "\n");
    assert_eq!(d.text(), "かこんにちは。");
}

#[test]
fn voice_commands() {
    let t = T::new();
    let d = t.fcitx();
    t.tap(&d);
    t.push(&[utterance(0.2, 1000), utterance(0.25, 600)].concat());
    assert!(d.doc.lock().unwrap().received.iter().any(|c| c == &["voiceaction", "send"]));
    assert_eq!(d.text(), "こんにちは。\n");
    t.push(&[utterance(0.3, 1000), utterance(0.35, 600)].concat());
    assert!(d.doc.lock().unwrap().received.iter().any(|c| c == &["voiceaction", "undo", "元気です。"]));
    assert_eq!(d.text(), "こんにちは。\n");
    t.push(&utterance(0.45, 600));
    assert_eq!(d.text(), "");
    t.push(&utterance(0.4, 600));
    assert_eq!(d.state(), "off");
}

#[test]
fn voice_commands_can_be_turned_off_and_long_speech_is_text() {
    let t = T::new();
    let d = t.fcitx();
    t.host.set_voice_commands(false);
    t.tap(&d);
    t.push(&utterance(0.25, 600));
    assert_eq!(d.text(), "送って");
    t.host.set_voice_commands(true);
    // 長い区切り（2 秒を超える）はコマンドとして見ない
    t.push(&utterance(0.25, 2500));
    assert_eq!(d.text(), "送って送って");
}

#[test]
fn stops_after_silence() {
    let t = T::new();
    let d = t.fcitx();
    t.host.set_continuous_idle_seconds(30);
    t.tap(&d);
    t.push(&sound(29_000, 0.0));
    assert_eq!(d.state(), "listen");
    t.push(&sound(2_000, 0.0));
    assert_eq!(d.state(), "off");
    assert_eq!(t.last_earcon(), Some(Kind::DoneEmpty));
    // 0 なら終えない
    t.host.set_continuous_idle_seconds(0);
    t.tap(&d);
    t.push(&sound(200_000, 0.0));
    assert_eq!(d.state(), "listen");
}

#[test]
fn toggle_key_listens() {
    let t = T::new();
    let d = t.fcitx();
    t.send(&d, &["voice", "toggle", "ja"]);
    assert_eq!(d.state(), "listen");
    t.push(&utterance(0.2, 1000));
    t.send(&d, &["voice", "toggle", "ja"]);
    assert_eq!(d.state(), "off");
    assert_eq!(d.text(), "こんにちは。");
}

/// ためた文より後の区切りが先に入らない。アプリが入力を終わらせた（reset）ときも、ためた文を入れる
#[test]
fn pending_keeps_order() {
    let t = T::new();
    let d = t.fcitx();
    t.japanese(&d);
    t.tap(&d);
    t.typ(&d, "ka");
    t.push(&utterance(0.2, 1000));
    t.send(&d, &["reset"]);
    assert_eq!(d.document(), "こんにちは。");
    t.push(&utterance(0.3, 1000));
    assert_eq!(d.document(), "こんにちは。元気です。");
}

/// マイクが使えなくても、打っている途中の文字は確定する。フロントへは off を知らせる
#[test]
fn microphone_unavailable_still_commits() {
    let t = T::with(true);
    let d = t.fcitx();
    t.japanese(&d);
    t.typ(&d, "ka");
    t.send(&d, &["voice", "down", "ja"]);
    assert_eq!(d.text(), "か");
    assert_eq!(d.state(), "off");
}

/// つなぎが切れたら録音を止める
#[test]
fn disconnect_stops_recording() {
    let t = T::new();
    let d = t.fcitx();
    t.tap(&d);
    assert!(t.fake.lock().unwrap().recording);
    t.send(&d, &["bye"]);
    assert!(!t.fake.lock().unwrap().recording);
}

/// 終えた直後に入力欄を移ったら、まだ届いていない区切りの結果は新しい欄に入れない
#[test]
fn blur_after_stop_drops_late_results() {
    let t = T::new();
    let d = t.fcitx();
    t.fake.lock().unwrap().manual = true;
    t.tap(&d);
    t.push(&[sound(500, 0.0), sound(800, 0.2)].concat());
    t.tap(&d);
    t.send(&d, &["voice", "blur"]);
    t.answer_waiting(&[0]);
    assert_eq!(d.text(), "");
}

/// 打っている途中の Esc は入力中の文字の取り消しに使い、聞き続けるモードは続ける。ためた文も消えない
#[test]
fn escape_while_typing_cancels_typing_only() {
    let t = T::new();
    let d = t.fcitx();
    t.japanese(&d);
    t.tap(&d);
    t.typ(&d, "ka");
    t.push(&utterance(0.2, 1000));
    t.send(&d, &["voice", "cancel"]);
    assert_eq!(d.state(), "listen");
    assert_eq!(d.text(), "こんにちは。");
    // 打っていなければ、Esc で終える
    t.send(&d, &["voice", "cancel"]);
    assert_eq!(d.state(), "off");
}

/// Windows: 録音を取り消した Esc は、離しもアプリへ渡さない
#[test]
fn windows_escape_up_is_taken_too() {
    let t = T::new();
    let d = t.dll(1, "windows");
    t.key(&d, true, 0x7B, 0);
    t.advance(100);
    t.key(&d, false, 0x7B, 0);
    d.doc.lock().unwrap().received.clear();
    d.doc.lock().unwrap().key_dones.clear();
    t.typ(&d, "\x1b");
    assert_eq!(d.doc.lock().unwrap().key_dones, vec!["done\t9\t1", "done\t9\t1"]);
    // 届いたのは音声の表示だけ（Esc の押しも離しも、エンジンが使った）
    assert!(d.doc.lock().unwrap().received.iter().all(|c| c[0] == "indicator" || c[0] == "hideindicator"));
    assert_eq!(d.text(), "");
}

/// close の後に届いた出来事は捨てる（Rust で足した決まり。設計 6 章）
#[test]
fn events_after_close_are_dropped() {
    let t = T::new();
    let d = t.fcitx();
    t.send(&d, &["voice", "down", "ja"]);
    t.advance(400);
    // 離す（答えは溜まるだけで、まだ届けない）
    let c: Arc<dyn Client> = d.clone();
    t.host.on_line(&c, &protocol::encode(&["voice", "up"]));
    let q = std::mem::take(&mut t.fake.lock().unwrap().queue);
    assert!(matches!(q.as_slice(), [VoiceEvent::HoldText { .. }]));
    // 長押しの答えが届く前に閉じる
    t.host.close();
    for ev in q {
        t.host.voice_event(ev);
    }
    assert_eq!(d.text(), "");
}

/// SPEC 8-19: フォーカスを動かさず別のつなぎ（visor）が録音を始めても、打っていた欄の文字はそこに確定する
#[test]
fn voice_from_another_client_commits_the_typing_where_it_was() {
    let t = T::new();
    let app = t.dll(1, "windows");
    let overlay = t.dll(2, "windows");
    t.japanese(&app);
    t.typ(&app, "ka");
    assert_eq!(app.text(), "[か]");
    t.send(&overlay, &["focus", "1"]);
    t.key(&overlay, true, 0x7B, 0);
    t.advance(1000);
    t.key(&overlay, false, 0x7B, 0);
    assert_eq!(overlay.text(), "長押しの文。");
    assert_eq!(app.text(), "か");
    assert_eq!(app.document(), "か");
}
