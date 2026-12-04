//! DesktopVoice のスレッド群の試験（設計 docs/RUST-PHASE3B-DESIGN.md 5 章の手順 4・6 章末の「手順 4 の試験に足す」）。
//! 本物の Host・VoiceSession に、偽のマイク（開くまでの時間を替えられる）と偽の確定のモデル（遅れ・panic）をつなぐ。
//! 見ること: 開くのに 0ms・900ms・1100ms・返らない（Off なら必ず閉じている）／panic する回を混ぜても答えは 1 回ずつ届き詰まらない（V4）／
//! 認識の途中で blur・切断しても古い文が入らない／close は固まらず close の後に届けない（V9）／録音を始めてすぐ止める操作の嵐

use kanade_dict::EmojiShortcodes;
use kanade_engine::{Engine, EngineSettings};
use kanade_host::protocol;
use kanade_host::{Client, Host};
use kanade_server::voice::{
    attach, AudioInput, AudioSource, DesktopVoice, FinalRecognizer, PartialRecognizer, Read, Slots, VoiceConfig, VoiceParts, CHUNK,
};
use kanade_voice::catalog::VoiceFinal;
use kanade_voice::signal::{gen, Part};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// マイクの代わり。開くまでの時間（`None` なら `release` が立つまで返らない）。開いている数を数える
#[derive(Clone)]
struct Mic {
    delay: Arc<Mutex<Option<Duration>>>,
    release: Arc<AtomicBool>,
    open_now: Arc<AtomicI32>,
    opened: Arc<AtomicU32>,
    /// 繰り返し流す音
    pattern: Arc<Vec<f32>>,
    /// 塊ごとに待つ時間（実時間より速く流す）
    pace: Duration,
    /// 0 以外なら、その数の塊を流したあと機器が消える（`Read::Gone`）
    gone_after: Arc<AtomicU32>,
}

impl Mic {
    fn new(pattern: Vec<f32>, pace: Duration) -> Mic {
        Mic {
            delay: Arc::new(Mutex::new(Some(Duration::ZERO))),
            release: Arc::new(AtomicBool::new(false)),
            open_now: Arc::new(AtomicI32::new(0)),
            opened: Arc::new(AtomicU32::new(0)),
            pattern: Arc::new(pattern),
            pace,
            gone_after: Arc::new(AtomicU32::new(0)),
        }
    }
    fn set_delay(&self, d: Option<Duration>) {
        *lock(&self.delay) = d;
    }
}

struct MicSource {
    mic: Mic,
    at: usize,
    chunks: u32,
}

impl AudioSource for MicSource {
    fn read(&mut self) -> Read {
        std::thread::sleep(self.mic.pace);
        let gone = self.mic.gone_after.load(Ordering::SeqCst);
        if gone != 0 && self.chunks >= gone {
            return Read::Gone("偽の機器が消えた".into());
        }
        self.chunks += 1;
        let p = &self.mic.pattern;
        let c: Vec<f32> = (0..CHUNK).map(|i| p[(self.at + i) % p.len()]).collect();
        self.at += CHUNK;
        Read::Chunk(c)
    }
}

impl Drop for MicSource {
    fn drop(&mut self) {
        self.mic.open_now.fetch_sub(1, Ordering::SeqCst);
    }
}

impl AudioInput for Mic {
    fn open(&mut self) -> Result<Box<dyn AudioSource>, String> {
        let delay = *lock(&self.delay);
        match delay {
            Some(d) => std::thread::sleep(d),
            None => {
                while !self.release.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        self.open_now.fetch_add(1, Ordering::SeqCst);
        self.opened.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(MicSource { mic: self.clone(), at: 0, chunks: 0 }))
    }
}

/// 確定のモデルの代わり。仕事の n 回目（0 から）に「文n」を返す。`panic_every` 回ごとに panic、遅れは種固定の乱数
struct FakeRec {
    n: Arc<AtomicU32>,
    delay_ms: u64,
    jitter: u64,
    panic_every: u32,
    seed: u32,
}

impl FinalRecognizer for FakeRec {
    fn transcribe(&mut self, pcm: &[f32]) -> Option<String> {
        let n = self.n.fetch_add(1, Ordering::SeqCst);
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let j = if self.jitter > 0 { self.seed as u64 % self.jitter } else { 0 };
        std::thread::sleep(Duration::from_millis(self.delay_ms + j));
        if self.panic_every > 0 && n % self.panic_every == self.panic_every - 1 {
            panic!("偽の認識が落ちた（{n}）");
        }
        if pcm.is_empty() {
            return None;
        }
        Some(format!("文{n}"))
    }
}

struct FakeSlots {
    rec: FakeRec,
    loaded: bool,
    /// 読んでいない状態から読んだ回数
    loads: Arc<AtomicU32>,
}

impl Slots for FakeSlots {
    fn get(&mut self, _english: bool, _chosen: VoiceFinal) -> Option<&mut dyn FinalRecognizer> {
        if !self.loaded {
            self.loads.fetch_add(1, Ordering::SeqCst);
        }
        self.loaded = true;
        Some(&mut self.rec)
    }
    fn loaded(&mut self, _english: bool) -> Option<(VoiceFinal, &mut dyn FinalRecognizer)> {
        self.loaded.then_some((kanade_voice::catalog::PARAKEET_EN, &mut self.rec as &mut dyn FinalRecognizer))
    }
    fn unload(&mut self) {
        self.loaded = false;
    }
    fn is_loaded(&self) -> bool {
        self.loaded
    }
    fn last_model(&self) -> Option<VoiceFinal> {
        None
    }
}

struct NoPartial;

impl PartialRecognizer for NoPartial {
    fn is_ready(&self) -> bool {
        false
    }
    fn recognize(&mut self, _pcm: &[f32]) -> Option<String> {
        None
    }
}

/// フロント（fcitx5 のふり）。入った文と、届いた行を持つ
struct Front {
    id: u32,
    lines: Mutex<Vec<Vec<String>>>,
}

impl Front {
    fn new(id: u32) -> Arc<Front> {
        Arc::new(Front { id, lines: Mutex::new(Vec::new()) })
    }
    fn commits(&self) -> Vec<String> {
        lock(&self.lines).iter().filter(|f| f.len() >= 4 && f[2] == "commit").map(|f| f[3].clone()).collect()
    }
    fn has(&self, cmd: &str, arg: &str) -> bool {
        lock(&self.lines).iter().any(|f| f.len() >= 4 && f[2] == cmd && f[3] == arg)
    }
    fn state(&self) -> String {
        lock(&self.lines).iter().rev().find(|f| f.len() >= 4 && f[2] == "voicestate").map_or("off".into(), |f| f[3].clone())
    }
    fn count(&self) -> usize {
        lock(&self.lines).len()
    }
}

impl Client for Front {
    fn id(&self) -> u32 {
        self.id
    }
    fn send(&self, lines: Vec<String>) {
        lock(&self.lines).extend(lines.iter().map(|l| protocol::decode(l)));
    }
}

struct Rig {
    host: Arc<Host>,
    voice: DesktopVoice,
    mic: Mic,
    front: Arc<Front>,
    client: Arc<dyn Client>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Rig {
    fn new(mic: Mic, rec: FakeRec) -> Rig {
        let engine = Engine::new(EngineSettings::default(), None, EmojiShortcodes::default_table());
        let host = Arc::new(Host::new(engine));
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let parts = VoiceParts {
            input: Box::new(mic.clone()),
            slots: Box::new(FakeSlots { rec, loaded: false, loads: Arc::default() }),
            partial: Box::new(NoPartial),
            log: Arc::new(move |s: &str| lock(&l).push(s.to_string())),
            data: std::env::temp_dir(),
            config: VoiceConfig { spoken_punctuation: false, ..VoiceConfig::default() },
            hold_wav: None,
        };
        let voice = attach(&host, parts).unwrap();
        let front = Front::new(1);
        let client: Arc<dyn Client> = front.clone();
        let rig = Rig { host, voice, mic, front, client, log };
        rig.line(&["hello", "1", "1", "fcitx5"]);
        rig
    }

    fn line(&self, f: &[&str]) {
        self.host.on_line(&self.client, &protocol::encode(f));
    }

    /// 裏の仕事が片付くまで（録音していない・汲み終えた・答えた）
    fn settle(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if self.voice.pending() == 0 && self.voice.active_rec() == 0 && !self.voice.opening() && self.mic.open_now.load(Ordering::SeqCst) == 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn close(&self) -> Duration {
        let t = Instant::now();
        self.host.close();
        assert!(self.voice.close(t + Duration::from_secs(1)), "音声のスレッドが 1 秒で終わらない");
        t.elapsed()
    }
}

/// 話す 0.8 秒・黙る 1.2 秒の繰り返し（区切りが 2 秒ごとに出る）
fn speech() -> Vec<f32> {
    gen(&[Part::Tone { ms: 800, peak16: 8000 }, Part::Noise { ms: 1200, seed: 7 }])
}

fn rec(delay_ms: u64) -> FakeRec {
    FakeRec { n: Arc::new(AtomicU32::new(0)), delay_ms, jitter: 0, panic_every: 0, seed: 1 }
}

fn wait_until(limit: Duration, f: impl Fn() -> bool) -> bool {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    f()
}

#[test]
fn hold_roundtrip_commits_text() {
    let r = Rig::new(Mic::new(speech(), Duration::from_millis(2)), rec(0));
    r.line(&["voice", "down", "ja"]);
    assert!(wait_until(Duration::from_secs(2), || r.front.state() == "hold"));
    // 300ms の合図（予約のスレッド）で長押しになる
    std::thread::sleep(Duration::from_millis(400));
    r.line(&["voice", "up"]);
    assert!(r.settle(Duration::from_secs(3)));
    // 先読み（get）は文字にしないので、最初の答えは 0 回目
    assert_eq!(r.front.commits(), vec!["文0".to_string()], "{:?}", lock(&r.log));
    assert!(r.close() < Duration::from_millis(1100));
}

#[test]
fn listen_segments_arrive_in_order_even_with_panics() {
    // 3 回に 1 回 panic・遅れはばらばら（作業は 1 本なので順は保たれるが、答えが抜けると以後が詰まる。V4）
    let fr = FakeRec { n: Arc::new(AtomicU32::new(0)), delay_ms: 5, jitter: 40, panic_every: 3, seed: 12345 };
    let r = Rig::new(Mic::new(speech(), Duration::from_millis(3)), fr);
    r.line(&["voice", "toggle", "ja"]);
    assert!(wait_until(Duration::from_secs(2), || r.front.state() == "listen"));
    // 区切りを十分に出す（2 秒の音が実時間の 3/100 で流れる＝約 60ms ごと）
    assert!(wait_until(Duration::from_secs(10), || r.front.commits().len() >= 6), "{:?}", lock(&r.log));
    r.line(&["voice", "toggle", "ja"]);
    assert!(r.settle(Duration::from_secs(5)), "片付かない: {:?}", lock(&r.log));
    let got: Vec<u32> = r.front.commits().iter().map(|t| t.trim_start_matches('文').parse().unwrap()).collect();
    // 先読みの get は数えないので、答えは 0,1,(2 は panic),3,4,(5),… の順
    assert!(got.windows(2).all(|w| w[0] < w[1]), "順が乱れた: {got:?}");
    assert!(got.iter().all(|n| n % 3 != 2), "panic した回の文が入った: {got:?}");
    assert!(got.len() >= 6);
    assert!(r.close() < Duration::from_millis(1100));
}

#[test]
fn blur_or_disconnect_during_recognition_drops_old_text() {
    for how in ["focus", "bye"] {
        // 認識は 1 つ 150ms（区切りがたまる）
        let r = Rig::new(Mic::new(speech(), Duration::from_millis(3)), rec(150));
        r.line(&["voice", "toggle", "ja"]);
        assert!(wait_until(Duration::from_secs(10), || !r.front.commits().is_empty()));
        // 区切りが積まれている途中で入力欄を移る・切れる
        std::thread::sleep(Duration::from_millis(200));
        match how {
            "focus" => r.line(&["focus", "0"]),
            _ => r.line(&["bye"]),
        }
        let before = r.front.commits();
        if how == "focus" {
            assert_eq!(r.front.state(), "off");
        }
        assert!(r.settle(Duration::from_secs(10)), "{how}: 片付かない {:?}", lock(&r.log));
        // blur・切断の後に届いた区切りの答えは入らない
        assert_eq!(r.front.commits(), before, "{how}: 古い文が入った");
        r.close();
    }
}

#[test]
fn close_is_prompt_and_delivers_nothing_after() {
    let r = Rig::new(Mic::new(speech(), Duration::from_millis(3)), rec(300));
    r.line(&["voice", "toggle", "ja"]);
    assert!(wait_until(Duration::from_secs(10), || !r.front.commits().is_empty()));
    std::thread::sleep(Duration::from_millis(100));
    let took = r.close();
    assert!(took < Duration::from_millis(1100), "close に {took:?}");
    let n = r.front.count();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(r.front.count(), n, "close の後に届いた");
    assert_eq!(r.mic.open_now.load(Ordering::SeqCst), 0, "close の後もマイクが開いている");
}

#[test]
fn open_timing_0_900_1100_and_never() {
    let r = Rig::new(Mic::new(speech(), Duration::from_millis(5)), rec(0));
    for (ms, ok) in [(0u64, true), (900, true), (1100, false)] {
        r.mic.set_delay(Some(Duration::from_millis(ms)));
        let t = Instant::now();
        r.line(&["voice", "toggle", "ja"]);
        let waited = t.elapsed();
        assert!(waited < Duration::from_millis(1300), "{ms}ms: 錠の中で {waited:?} 待った");
        assert_eq!(r.front.state() == "listen", ok, "{ms}ms");
        if ok {
            r.line(&["voice", "toggle", "ja"]);
        } else {
            assert!(r.front.has("indicator", &kanade_strings::text(false, "voice.mic_unavailable", &[])));
        }
        // Off なら必ず閉じている（遅れて開いたものも録音のスレッドが閉じる）
        assert!(r.settle(Duration::from_secs(3)), "{ms}ms: マイクが残った {}", r.mic.open_now.load(Ordering::SeqCst));
    }
    // 返らない: 1 秒であきらめ、返らない間の次の start は待たずに false
    r.mic.set_delay(None);
    r.line(&["voice", "toggle", "ja"]);
    assert_eq!(r.front.state(), "off");
    let t = Instant::now();
    r.line(&["voice", "down", "ja"]);
    assert!(t.elapsed() < Duration::from_millis(200), "開く途中の次の start が待った: {:?}", t.elapsed());
    assert_eq!(r.front.state(), "off");
    r.mic.release.store(true, Ordering::SeqCst);
    assert!(r.settle(Duration::from_secs(3)), "返った後に閉じていない");
    assert_eq!(r.mic.opened.load(Ordering::SeqCst), 4, "開いた回数（0・900・1100・返らない）");
    // その後はふつうに使える
    r.mic.set_delay(Some(Duration::ZERO));
    r.line(&["voice", "toggle", "ja"]);
    assert_eq!(r.front.state(), "listen");
    r.line(&["voice", "toggle", "ja"]);
    assert!(r.settle(Duration::from_secs(3)));
    r.close();
}

#[test]
fn start_stop_storm_never_hangs_and_leaves_mic_closed() {
    for seed in [1u32, 2, 3] {
        let fr = FakeRec { n: Arc::new(AtomicU32::new(0)), delay_ms: 0, jitter: 15, panic_every: 7, seed: seed * 7919 };
        let r = Rig::new(Mic::new(speech(), Duration::from_millis(1)), fr);
        let mut x = seed.wrapping_mul(2_654_435_761) | 1;
        let mut next = |n: u32| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x % n
        };
        let started = Instant::now();
        for _ in 0..300 {
            r.mic.set_delay(Some(Duration::from_millis([0, 0, 0, 5, 30][next(5) as usize])));
            match next(8) {
                0 | 1 => r.line(&["voice", "down", "ja"]),
                2 | 3 => r.line(&["voice", "up"]),
                4 => r.line(&["voice", "toggle", "ja"]),
                5 => r.line(&["voice", "cancel"]),
                6 => r.line(&["focus", "1"]),
                _ => r.line(&["voice", "blur"]),
            }
            std::thread::sleep(Duration::from_millis(next(25) as u64));
        }
        // 終える（どの状態からでも）
        r.line(&["voice", "cancel"]);
        r.line(&["voice", "up"]);
        if r.front.state() == "listen" {
            r.line(&["voice", "toggle", "ja"]);
        }
        assert!(r.settle(Duration::from_secs(5)), "種 {seed}: 片付かない（pending {} active {} open {}）", r.voice.pending(), r.voice.active_rec(), r.mic.open_now.load(Ordering::SeqCst));
        assert!(started.elapsed() < Duration::from_secs(60));
        // 生きている: 長押しで 1 文入る
        let n = r.front.commits().len();
        r.line(&["voice", "down", "ja"]);
        std::thread::sleep(Duration::from_millis(400));
        r.line(&["voice", "up"]);
        assert!(wait_until(Duration::from_secs(3), || r.front.commits().len() > n || r.voice.pending() == 0));
        assert!(r.settle(Duration::from_secs(3)));
        assert!(r.close() < Duration::from_millis(1100));
    }
}

/// 録音の途中でマイクが消えたら、録音を閉じて表示（voicestate）も録音していない状態に戻す（押している間・聞き続けるモードの両方）
#[test]
fn mic_lost_during_recording_returns_state_to_off() {
    for (down, up_state) in [(["voice", "down", "ja"], "hold"), (["voice", "toggle", "ja"], "listen")] {
        let mic = Mic::new(speech(), Duration::from_millis(5));
        mic.gone_after.store(100, Ordering::SeqCst); // 約 0.5 秒後に消える
        let r = Rig::new(mic, rec(0));
        r.line(&down);
        assert!(wait_until(Duration::from_secs(2), || r.front.state() == up_state), "{up_state}: {:?}", lock(&r.log));
        assert!(wait_until(Duration::from_secs(3), || r.front.state() == "off"), "{up_state} のまま: {:?}", lock(&r.log));
        assert!(r.settle(Duration::from_secs(3)), "片付かない: {:?}", lock(&r.log));
        assert!(lock(&r.log).iter().any(|l| l.contains("録音の機器が消えた")));
        // 押し直せばまた録れる（消えた回を引きずらない）
        r.mic.gone_after.store(0, Ordering::SeqCst);
        r.line(&down);
        assert!(wait_until(Duration::from_secs(2), || r.front.state() == up_state), "再開できない: {:?}", lock(&r.log));
        if up_state == "hold" {
            std::thread::sleep(Duration::from_millis(400)); // 300ms 未満で離すと「軽く押した」扱いで聞き続けるモードに入る
            r.line(&["voice", "up"]);
        } else {
            r.line(&["voice", "toggle", "ja"]);
        }
        assert!(
            r.settle(Duration::from_secs(5)),
            "{up_state}: pending={} active={} open_now={} state={}",
            r.voice.pending(),
            r.voice.active_rec(),
            r.mic.open_now.load(Ordering::SeqCst),
            r.front.state()
        );
        assert!(r.close() < Duration::from_millis(1100));
    }
}

/// 録音中に次の start が来たら、Kotlin と同じく前の回を続ける（番号だけ付け替わり、止めると今の番号で答える）
#[test]
fn start_while_recording_continues_previous_take() {
    use kanade_server::voice::VoiceSink;
    use kanade_voice::session::VoiceEvent;
    struct Sink(Mutex<Vec<VoiceEvent>>);
    impl VoiceSink for Sink {
        fn voice_event(&self, ev: VoiceEvent) {
            lock(&self.0).push(ev);
        }
    }
    let sink = Arc::new(Sink(Mutex::new(Vec::new())));
    let weak: std::sync::Weak<dyn VoiceSink> = Arc::downgrade(&(sink.clone() as Arc<dyn VoiceSink>));
    let mic = Mic::new(speech(), Duration::from_millis(2));
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    let parts = VoiceParts {
        input: Box::new(mic.clone()),
        slots: Box::new(FakeSlots { rec: rec(0), loaded: false, loads: Arc::default() }),
        partial: Box::new(NoPartial),
        log: Arc::new(move |s: &str| lock(&l).push(s.to_string())),
        data: std::env::temp_dir(),
        config: VoiceConfig { spoken_punctuation: false, ..VoiceConfig::default() },
        hold_wav: None,
    };
    let (voice, mut service, _sched) = DesktopVoice::start(weak, parts).unwrap();
    assert!(service.start(false, 1));
    std::thread::sleep(Duration::from_millis(200));
    assert!(service.start(false, 2), "続けるので true");
    assert_eq!(mic.opened.load(Ordering::SeqCst), 1, "マイクを開き直さない");
    assert_eq!(voice.active_rec(), 2);
    std::thread::sleep(Duration::from_millis(200));
    service.stop(2);
    assert!(wait_until(Duration::from_secs(3), || lock(&sink.0).iter().any(|e| matches!(e, VoiceEvent::HoldText { rec: 2, text: Some(_) }))), "{:?}", lock(&log));
    assert!(!lock(&sink.0).iter().any(|e| matches!(e, VoiceEvent::HoldText { rec: 1, .. })));
    assert!(wait_until(Duration::from_secs(2), || mic.open_now.load(Ordering::SeqCst) == 0));
    assert!(voice.close(Instant::now() + Duration::from_secs(1)));
}

/// 使わない時間が続いたら確定のモデルを放す（録音中は放さない）
#[test]
fn idle_model_is_unloaded_after_configured_time() {
    let r = Rig::new(Mic::new(speech(), Duration::from_millis(2)), rec(0));
    r.voice.set_config(|c| c.unload_after = Some(Duration::from_millis(600)));
    r.line(&["voice", "down", "ja"]);
    assert!(wait_until(Duration::from_secs(2), || r.front.state() == "hold"));
    std::thread::sleep(Duration::from_millis(400));
    r.line(&["voice", "up"]);
    assert!(r.settle(Duration::from_secs(3)));
    assert!(wait_until(Duration::from_secs(5), || lock(&r.log).iter().any(|l| l.contains("音声のモデルを放した"))), "{:?}", lock(&r.log));
    assert!(r.close() < Duration::from_millis(1100));
}

/// VoiceService を直に呼ぶ試験の組み立て（session を通らない競りの形を作る）
type Events = Arc<Mutex<Vec<kanade_voice::session::VoiceEvent>>>;
struct Direct {
    events: Events,
    voice: DesktopVoice,
    service: Box<dyn kanade_voice::session::VoiceService>,
    log: Arc<Mutex<Vec<String>>>,
    _keep: (Arc<dyn kanade_server::voice::VoiceSink>, Box<dyn kanade_voice::session::Scheduler>),
}
fn direct(mic: &Mic, config: VoiceConfig, loads: Arc<AtomicU32>) -> Direct {
    use kanade_server::voice::VoiceSink;
    use kanade_voice::session::VoiceEvent;
    struct Sink(Events);
    impl VoiceSink for Sink {
        fn voice_event(&self, ev: VoiceEvent) {
            lock(&self.0).push(ev);
        }
    }
    let events: Events = Arc::default();
    let sink: Arc<dyn VoiceSink> = Arc::new(Sink(events.clone()));
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    let parts = VoiceParts {
        input: Box::new(mic.clone()),
        slots: Box::new(FakeSlots { rec: rec(0), loaded: false, loads }),
        partial: Box::new(NoPartial),
        log: Arc::new(move |s: &str| lock(&l).push(s.to_string())),
        data: std::env::temp_dir(),
        config,
        hold_wav: None,
    };
    let (voice, service, sched) = DesktopVoice::start(Arc::downgrade(&sink), parts).unwrap();
    Direct { events, voice, service, log, _keep: (sink, sched) }
}

/// 機器が消えた回を、送りのスレッドが片付けた後で止めても（離すのと消えるのが重なった形）、答えは 1 回届く（空の答え。V4）
#[test]
fn stop_after_mic_lost_still_answers_once() {
    use kanade_voice::session::VoiceEvent;
    let mic = Mic::new(speech(), Duration::from_millis(2));
    mic.gone_after.store(50, Ordering::SeqCst);
    let Direct { events, voice, mut service, log, _keep } =
        direct(&mic, VoiceConfig { spoken_punctuation: false, ..VoiceConfig::default() }, Arc::default());
    assert!(service.start(false, 1));
    assert!(wait_until(Duration::from_secs(3), || lock(&events).iter().any(|e| matches!(e, VoiceEvent::Lost { rec: 1 }))), "{:?}", lock(&log));
    service.stop(1);
    assert!(
        wait_until(Duration::from_secs(3), || lock(&events).iter().any(|e| matches!(e, VoiceEvent::HoldText { rec: 1, text: None }))),
        "答えが来ない: {:?}",
        lock(&log)
    );
    assert!(wait_until(Duration::from_secs(2), || voice.pending() == 0), "pending={}", voice.pending());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(lock(&events).iter().filter(|e| matches!(e, VoiceEvent::HoldText { .. })).count(), 1);
    assert!(voice.close(Instant::now() + Duration::from_secs(1)));
}

/// 止めてから認識の仕事を積むまでの間（録音のスレッドが閉じるのを待つ間）に、確定のモデルを放して読み直さない
#[test]
fn model_is_not_unloaded_between_stop_and_recognition() {
    use kanade_voice::session::VoiceEvent;
    // 1 塊ごとに 400ms 待つマイク: 止めてから録音のスレッドが閉じるまで最大 400ms かかる（作業のスレッドの待ち 200ms より長い）
    let mic = Mic::new(speech(), Duration::from_millis(400));
    let loads = Arc::new(AtomicU32::new(0));
    let config = VoiceConfig { spoken_punctuation: false, unload_after: Some(Duration::from_millis(1)), ..VoiceConfig::default() };
    let Direct { events, voice, mut service, log, _keep } = direct(&mic, config, loads.clone());
    for rec in 1..=3 {
        assert!(service.start(false, rec));
        std::thread::sleep(Duration::from_millis(900));
        service.stop(rec);
        assert!(
            wait_until(Duration::from_secs(5), || lock(&events).iter().any(|e| matches!(e, VoiceEvent::HoldText { rec: r, .. } if *r == rec))),
            "{:?}",
            lock(&log)
        );
        assert!(wait_until(Duration::from_secs(3), || voice.pending() == 0));
        assert_eq!(loads.load(Ordering::SeqCst), rec, "回 {rec}: 録音を始めた先読みの 1 回だけ読む（{:?}）", lock(&log));
        // 次の回の前に放されるのを待つ（使わない時間 1ms）
        assert!(wait_until(Duration::from_secs(2), || lock(&log).iter().filter(|l| l.contains("音声のモデルを放した")).count() as u32 == rec));
    }
    assert!(voice.close(Instant::now() + Duration::from_secs(1)));
}
