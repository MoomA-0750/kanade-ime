//! Kotlin の `VoiceTest`（9）・`ContinuousSegmenterTest`（8）・`VoiceEarconTest`（1）の写し
mod common;
use common::*;
use kanade_voice::earcon;
use kanade_voice::fillers;
use kanade_voice::spoken::SpokenPunctuation;
use kanade_voice::{ContinuousSegmenter, EndpointEvent, PauseSplitter, SegEvent, VoiceCommand, VoiceEndpointer};

fn sp(t: &str) -> String {
    SpokenPunctuation::default_table().apply(t, true)
}

// ---- VoiceTest ----
#[test]
fn spoken_punctuation() {
    assert_eq!("今日は晴れ。", sp("今日は晴れ句点"));
    // 認識が付けた句読点と重なったら一つに
    assert_eq!("今日は晴れ。明日は雨、", sp("今日は晴れ、句点。明日は雨読点"));
    assert_eq!("はい\nいいえ", sp("はい改行いいえ"));
    assert_eq!("「こんにちは」と言った", sp("かぎかっここんにちはかぎかっことじと言った"));
    assert_eq!("本当？", sp("本当はてなマーク"));
    assert_eq!("（注）", sp("括弧注括弧閉じ"));
    // 普通の言葉はそのまま
    assert_eq!("かっこいい車", sp("かっこいい車"));
    assert_eq!("今日は晴れです。", sp("今日は晴れです。"));
}

#[test]
fn endpointer() {
    let mut e = VoiceEndpointer::default();
    // 静か（雑音の床を覚える）
    for _ in 0..10 {
        assert_eq!(None, e.feed(0.002, 100));
    }
    // 話し始め
    assert_eq!(None, e.feed(0.05, 100));
    assert_eq!(Some(EndpointEvent::Start), e.feed(0.05, 100));
    // 話している間の短い間は区切らない
    for _ in 0..3 {
        assert_eq!(None, e.feed(0.002, 100));
    }
    assert_eq!(None, e.feed(0.05, 100));
    // 0.7 秒静かなら話し終わり
    for _ in 0..6 {
        assert_eq!(None, e.feed(0.002, 100));
    }
    assert_eq!(Some(EndpointEvent::End), e.feed(0.002, 100));
    // 小さな物音は話し始めにしない
    assert_eq!(None, e.feed(0.006, 100));
    assert_eq!(None, e.feed(0.006, 100));
}

#[test]
fn long_speech_is_cut_endpointer() {
    let mut e = VoiceEndpointer::new(700, 150, 1000);
    for _ in 0..5 {
        e.feed(0.002, 100);
    }
    e.feed(0.05, 100);
    assert_eq!(Some(EndpointEvent::Start), e.feed(0.05, 100));
    let events: Vec<_> = (0..10).filter_map(|_| e.feed(0.05, 100)).collect();
    // 区切ったあとも話し続けていれば、次の区切りが始まる
    assert_eq!(vec![EndpointEvent::End, EndpointEvent::Start], events);
}

#[test]
fn maru_and_ten_only_at_the_end_of_a_sentence() {
    assert_eq!("今日は晴れです。明日は雨", sp("今日は晴れですまる。明日は雨"));
    assert_eq!("今日は晴れです。", sp("今日は晴れですまる"));
    // 文の途中の「丸い」「点数」「100点」はそのまま
    assert_eq!("丸い月", sp("丸い月"));
    assert_eq!("100点。", sp("100点。"));
    assert_eq!("てんぷら", sp("てんぷら"));
    // 「くてん」の聞き違い（九点）も、文の切れ目なら句点
    assert_eq!("終わりました。次は", sp("終わりました九点、次は"));
    assert_eq!("九点差で勝った", sp("九点差で勝った"));
    assert_eq!("はい、そうです", sp("はい当店、そうです"));
    assert_eq!("当店のおすすめ", sp("当店のおすすめ"));
    // 「くてん」の「く」が落ちて「点」になったもの（文の終わりの形の後ろ）は句点
    assert_eq!("今日はいい天気です。", sp("今日はいい天気です点。"));
    assert_eq!("はい、", sp("はい点"));
}

#[test]
fn custom_table_adds_and_removes_words() {
    let table = SpokenPunctuation::from_text("ほし ★\n# くてんは消した\nかいぎょう \\n");
    assert_eq!("いいね★", table.apply("いいねほし", true));
    assert_eq!("終わり句点", table.apply("終わり句点", true));
    assert_eq!("一\n二", table.apply("一かいぎょう二", true));
}

#[test]
fn auto_punctuation_can_be_turned_off() {
    // 認識が付けた「、」は捨て、話した「くてん」は残す
    let d = SpokenPunctuation::default_table();
    assert_eq!("今日は晴れ明日は雨。", d.apply("今日は晴れ、明日は雨くてん", false));
    assert_eq!("本当？", d.apply("本当？", false));
}

#[test]
fn fillers_are_removed() {
    assert_eq!("今日は雨です", fillers::remove("えーと、今日は雨です"));
    assert_eq!("今日は雨です", fillers::remove("えと今日は雨です"));
    assert_eq!("今日は、雨です", fillers::remove("今日は、えー、雨です"));
    assert_eq!("あの人です", fillers::remove("あの人です"));
    assert_eq!("ええ、そうです", fillers::remove("ええ、そうです"));
}

#[test]
fn commands_match_only_the_whole_segment() {
    assert_eq!(Some(VoiceCommand::Send), VoiceCommand::matching("送信して。"));
    assert_eq!(Some(VoiceCommand::Stop), VoiceCommand::matching("ストップ"));
    assert_eq!(None, VoiceCommand::matching("これを送信して"));
    assert_eq!(None, VoiceCommand::matching(""));
}

fn tone16(ms: usize) -> Vec<f32> {
    (0..16 * ms).map(|i| ((i as f64 * 0.1).sin() * 0.3) as f32).collect()
}

fn silence16(ms: usize) -> Vec<f32> {
    vec![0.0; 16 * ms]
}

#[test]
fn pauses_split_the_recording() {
    let pcm = [tone16(1500), silence16(800), tone16(600), silence16(200), tone16(300)].concat();
    let spans = PauseSplitter::split(&pcm, 16000, 500, 120);
    // 0.8 秒の間で分かれ、0.2 秒の間はつながる
    assert_eq!(2, spans.len());
    assert_eq!(1500, spans[0].length() * 1000 / 16000);
    assert_eq!(1100, spans[1].length() * 1000 / 16000);
}

// ---- ContinuousSegmenterTest ----
const RATE: usize = 16_000;

/// `ms` の長さの音（`amp` の正弦波。0 なら小さな雑音）
fn sound(ms: usize, amp: f32) -> Vec<f32> {
    let n = RATE * ms / 1000;
    let mut rnd = JavaRandom::new(ms as i64);
    (0..n)
        .map(|i| if amp == 0.0 { (rnd.next_float() - 0.5) * 0.004 } else { amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / RATE as f64).sin() as f32 })
        .collect()
}

/// `pcm` を `chunk` 標本ずつ流し、出来事を（出た位置の標本と一緒に）返す
fn run(s: &mut ContinuousSegmenter, pcm: &[f32], chunk: usize) -> Vec<(usize, SegEvent)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < pcm.len() {
        let end = (at + chunk).min(pcm.len());
        for e in s.feed(&pcm[at..end]) {
            out.push((end, e));
        }
        at = end;
    }
    out
}

fn describe(events: &[(usize, SegEvent)]) -> Vec<String> {
    events
        .iter()
        .map(|(at, e)| {
            let t = at / (RATE / 10);
            match e {
                SegEvent::Segment(p) => format!("seg@{t}:{}", p.len() / (RATE / 10)),
                SegEvent::Start => format!("start@{t}"),
                SegEvent::Idle => format!("idle@{t}"),
            }
        })
        .collect()
}

fn sample() -> Vec<f32> {
    [sound(1000, 0.0), sound(1000, 0.2), sound(1000, 0.0), sound(500, 0.2), sound(61_000, 0.0)].concat()
}

#[test]
fn two_segments_then_idle() {
    let events = describe(&run(&mut ContinuousSegmenter::new(RATE as u32, 60_000), &sample(), 1600));
    assert_eq!(5, events.len(), "{events:?}");
    assert!(events[0].starts_with("start@"), "{events:?}");
    assert!(events[1].starts_with("seg@"), "{events:?}");
    assert!(events[2].starts_with("start@"), "{events:?}");
    assert!(events[3].starts_with("seg@"), "{events:?}");
    assert!(events[4].starts_with("idle@"), "{events:?}");
    // 時間切れは、最後に話し終えてから 60 秒すぎたところ（話し終わりは 0.7 秒の無音のあと）
    let last_end: usize = events[3].split('@').nth(1).unwrap().split(':').next().unwrap().parse().unwrap();
    let idle_at: usize = events[4].split('@').nth(1).unwrap().parse().unwrap();
    assert_eq!(last_end + 601, idle_at);
}

#[test]
fn chunk_size_does_not_matter() {
    let s = sample();
    let a = describe(&run(&mut ContinuousSegmenter::new(RATE as u32, 60_000), &s, 1600));
    let b = describe(&run(&mut ContinuousSegmenter::new(RATE as u32, 60_000), &s, 160));
    let c = describe(&run(&mut ContinuousSegmenter::new(RATE as u32, 60_000), &s, 7));
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[test]
fn segment_keeps_pre_roll_and_speech() {
    let events = run(&mut ContinuousSegmenter::new(RATE as u32, 0), &sample(), 1600);
    let first = events.iter().find_map(|(_, e)| if let SegEvent::Segment(p) = e { Some(p) } else { None }).unwrap();
    // 話した 1 秒・話し始めの前の 0.5 秒まで・話し終わりの 0.7 秒の無音
    let seconds = first.len() as f64 / RATE as f64;
    assert!((2.0..=2.4).contains(&seconds), "区切りの長さ {seconds} 秒");
    // idleMs = 0 なら時間切れにしない
    assert!(events.iter().all(|(_, e)| *e != SegEvent::Idle));
}

#[test]
fn long_speech_is_cut() {
    let pcm = [sound(1000, 0.0), sound(25_000, 0.2)].concat();
    let events = run(&mut ContinuousSegmenter::new(RATE as u32, 0), &pcm, 1600);
    assert_eq!(1, events.iter().filter(|(_, e)| matches!(e, SegEvent::Segment(_))).count());
}

#[test]
fn flush_returns_speech_in_progress() {
    let mut s = ContinuousSegmenter::new(RATE as u32, 0);
    s.feed(&[sound(1000, 0.0), sound(800, 0.2)].concat());
    assert!(s.in_speech());
    let pcm = s.flush().expect("話している途中の音");
    assert!(pcm.len() > RATE * 8 / 10);
    assert!(!s.in_speech());
    assert_eq!(0, s.buffered_samples());
    // 話していないなら None
    s.feed(&sound(1000, 0.0));
    assert!(s.flush().is_none());
}

#[test]
fn quiet_does_not_pile_up() {
    let mut s = ContinuousSegmenter::new(RATE as u32, 0);
    s.feed(&sound(30_000, 0.0));
    assert!(s.buffered_samples() <= RATE, "{}", s.buffered_samples());
}

#[test]
fn command_candidate() {
    let c = |p: &[Vec<f32>]| VoiceCommand::is_candidate(&p.concat(), RATE as u32);
    assert!(c(&[sound(700, 0.0), sound(800, 0.2), sound(700, 0.0)]));
    assert!(!c(&[sound(700, 0.0), sound(3000, 0.2), sound(700, 0.0)]));
    assert!(!c(&[sound(700, 0.0), sound(800, 0.2), sound(800, 0.0), sound(800, 0.2), sound(700, 0.0)]));
}

/// 本物の声（リポジトリの見本）でも区切りが出て、話した音は全部どこかの区切りに入る
#[test]
fn real_voice_sample() {
    let pcm = [wav_sample(), sound(1500, 0.0)].concat();
    let mut s = ContinuousSegmenter::new(RATE as u32, 0);
    let events = run(&mut s, &pcm, 1600);
    assert!(events.iter().any(|(_, e)| matches!(e, SegEvent::Segment(_))));
    assert!(!s.in_speech());
}

// ---- VoiceEarconTest ----
#[test]
fn earcon_short_quiet_and_starts_at_once() {
    for kind in earcon::Kind::ALL {
        let pcm = earcon::pcm(kind, 0.0);
        let ms = pcm.len() * 1000 / earcon::SAMPLE_RATE as usize;
        assert!((300..=700).contains(&ms), "{kind:?} の長さ {ms} ms");
        // 先頭の無音は 5ms 以内（アタック 1ms で立ち上がる）
        let first_loud = pcm.iter().position(|&x| (x as i32).abs() > 100).expect("音がある");
        assert!(first_loud <= earcon::SAMPLE_RATE as usize / 200, "{kind:?} の先頭の無音 {first_loud}");
        // ピークは −1dBFS より十分小さい
        assert!(pcm.iter().map(|&x| (x as i32).abs()).max().unwrap() < (32767.0 * 0.2) as i32, "{kind:?} のピーク");
        // 最後は 0 に戻る（ぷつっと鳴らない）
        assert!((*pcm.last().unwrap() as i32).abs() < 50, "{kind:?} の終わり");
    }
}
