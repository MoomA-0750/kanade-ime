//! 再変換（SPEC 4-9）とアプリごとの打ち始め（SPEC 2-6）。Kotlin の `EngineHostTest` の写し。
//! 偽の辞書の変換は「かな」→「{かな}」なので、Kotlin の「仮名」の代わりにこれを選ぶ

use kanade_dict::EmojiShortcodes;
use kanade_engine::{parse_app_rules, CandidateSource, Engine, EngineSettings, FakeSource};
use kanade_host::{protocol, Client, Host};
use std::sync::{Arc, Mutex};

const WORD: &str = "{かな}";

#[derive(Default)]
struct Screen {
    document: String,
    composition: String,
    /// アプリで選んでいる文字（`document` の末尾にあることにする）
    selection: String,
    japanese: bool,
    startim: Option<bool>,
}

impl Screen {
    fn replace_selection(&mut self) {
        let keep = self.document.len() - self.selection.len();
        self.document.truncate(keep);
        self.selection.clear();
    }
}

struct Conn(Mutex<Vec<String>>);

impl Client for Conn {
    fn id(&self) -> u32 {
        1
    }
    fn send(&self, lines: Vec<String>) {
        self.0.lock().unwrap().extend(lines);
    }
}

/// Kotlin の `FakeDll` の、この試験に要る分
struct Dll {
    host: Host,
    conn: Arc<Conn>,
    s: Screen,
    next: i32,
}

impl Dll {
    fn new(rules: &str, kind: &str) -> Dll {
        let source: Arc<dyn CandidateSource> = Arc::new(FakeSource::new(false));
        let host = Host::new(Engine::new(EngineSettings::default(), Some(source), EmojiShortcodes::default_table()));
        host.set_app_rules(parse_app_rules(rules));
        let mut d = Dll { host, conn: Arc::new(Conn(Mutex::default())), s: Screen::default(), next: 1 };
        d.send(&["hello", "1", "1", kind]);
        d
    }

    /// 行を送り、返った行を画面に当てる。`done` の consumed を返す
    fn send(&mut self, fields: &[&str]) -> bool {
        let client: Arc<dyn Client> = self.conn.clone();
        self.host.on_line(&client, &protocol::encode(fields));
        let lines = std::mem::take(&mut *self.conn.0.lock().unwrap());
        let mut consumed = false;
        for line in lines {
            let f = protocol::decode(&line);
            if f[0] == "done" {
                consumed = f[2] == "1";
                continue;
            }
            match f[2].as_str() {
                "compose" => {
                    if !f[3].is_empty() {
                        self.s.replace_selection();
                    }
                    self.s.composition = f[3].clone();
                }
                "commit" => {
                    self.s.replace_selection();
                    self.s.composition.clear();
                    self.s.document.push_str(&f[3]);
                }
                "mode" => self.s.japanese = f[3] == "1",
                "startim" => self.s.startim = Some(f[3] == "1"),
                _ => {}
            }
        }
        consumed
    }

    fn key(&mut self, vk: i32, char: char, mods: i32) {
        for down in [true, false] {
            let id = self.next.to_string();
            self.next += 1;
            let (vk_s, ch, m) = (vk.to_string(), if down { char as u32 } else { 0 }.to_string(), mods.to_string());
            let mut f = vec!["key", &id, if down { "d" } else { "u" }, &vk_s, &ch, &m, "0"];
            let selected = self.s.selection.clone();
            let may = matches!((vk, mods), (0x1C | 0x15, _) | (32, 0) | (0x52, 3));
            if down && may && self.s.composition.is_empty() && !selected.is_empty() {
                f.push(&selected);
            }
            if !self.send(&f) && down {
                // アプリがふだんのキーを受ける
                if char >= ' ' && mods & !1 == 0 {
                    self.s.replace_selection();
                    self.s.document.push(char);
                } else if vk == 13 {
                    self.s.document.push('\n');
                }
            }
        }
    }

    /// 英字はそのまま打ち、`{名前}` はキー
    fn typ(&mut self, script: &str) {
        let mut rest = script;
        while let Some(c) = rest.chars().next() {
            if c == '{' {
                let end = rest.find('}').unwrap();
                match &rest[1..end] {
                    "Space" => self.key(32, ' ', 0),
                    "Enter" => self.key(13, '\0', 0),
                    "Esc" => self.key(27, '\0', 0),
                    "Henkan" => self.key(0x1C, '\0', 0),
                    "Muhenkan" => self.key(0x1D, '\0', 0),
                    "Ctrl+Space" => self.key(32, '\0', 2),
                    "Ctrl+Shift+R" => self.key(0x52, '\0', 3),
                    other => panic!("知らないキー {other}"),
                }
                rest = &rest[end + 1..];
            } else {
                self.key(c.to_ascii_uppercase() as i32, c, 0);
                rest = &rest[c.len_utf8()..];
            }
        }
    }

    fn select(&mut self, text: &str) {
        if !self.s.document.ends_with(text) {
            self.s.document.push_str(text);
        }
        self.s.selection = text.into();
    }

    fn field(&mut self, kind: &str) {
        self.send(&["field", kind, "", ""]);
    }

    /// 新しいフロントの順番: focus 1 → title → field
    fn enter(&mut self, app: &str, title: &str) {
        self.send(&["focus", "1"]);
        self.send(&["title", title]);
        self.send(&["field", "normal", app, ""]);
    }

    fn text(&self) -> String {
        if self.s.composition.is_empty() {
            self.s.document.clone()
        } else {
            format!("{}[{}]", self.s.document, self.s.composition)
        }
    }

    fn japanese(&self) -> bool {
        self.host.is_japanese()
    }
}

/// 確定した語を選んだ状態にする（日本語オン）
fn selected_word() -> Dll {
    let mut d = Dll::new("", "fake");
    d.typ("{Henkan}kana{Space}{Enter}");
    assert_eq!(d.text(), WORD);
    d.select(WORD);
    d
}

#[test]
fn space_reconverts_selection_and_escape_restores() {
    let mut d = selected_word();
    d.typ("{Space}");
    assert_eq!(d.text(), format!("[{WORD}]"));
    d.typ("{Space}");
    assert_ne!(d.text(), format!("[{WORD}]"));
    d.typ("{Esc}");
    assert_eq!(d.text(), WORD);
}

#[test]
fn henkan_turns_japanese_on_and_reconverts() {
    let mut d = selected_word();
    d.typ("{Muhenkan}{Henkan}");
    assert!(d.japanese());
    assert_eq!(d.text(), format!("[{WORD}]"));
    d.typ("{Enter}");
    assert_eq!(d.text(), WORD);
}

#[test]
fn ctrl_shift_r_reconverts_from_on_and_off() {
    for prefix in ["", "{Muhenkan}"] {
        let mut d = selected_word();
        d.typ(&format!("{prefix}{{Ctrl+Shift+R}}"));
        assert!(d.japanese());
        assert_eq!(d.text(), format!("[{WORD}]"));
        d.typ("{Esc}");
        assert_eq!(d.text(), WORD);
    }
}

#[test]
fn ctrl_shift_r_stays_with_the_app_for_ascii_or_secret() {
    let mut ascii = selected_word();
    ascii.typ("{Muhenkan}abc");
    ascii.s.document = "abc".into();
    ascii.select("abc");
    ascii.typ("{Ctrl+Shift+R}");
    assert!(!ascii.japanese());
    assert_eq!(ascii.text(), "abc");
    let mut secret = selected_word();
    secret.field("secret");
    secret.typ("{Muhenkan}{Ctrl+Shift+R}");
    assert!(!secret.japanese());
    assert_eq!(secret.text(), WORD);
}

#[test]
fn space_does_not_reconvert_when_off_or_ascii_or_secret() {
    // 日本語オフの Space は、選んだ文字を空白に置き換える
    let mut off = selected_word();
    off.typ("{Muhenkan}{Space}");
    assert_eq!(off.text(), " ");
    // 英数字だけの選択も同じ（日本語オン）
    let mut ascii = selected_word();
    ascii.typ("{Muhenkan}abc{Henkan}");
    ascii.select("abc");
    ascii.typ("{Space}");
    assert!(!ascii.text().contains("abc") && !ascii.text().contains('['), "{}", ascii.text());
    // 秘密の欄では再変換しない
    let mut secret = selected_word();
    secret.field("secret");
    secret.typ("{Henkan}");
    assert_eq!(secret.text(), WORD);
}

#[test]
fn unreadable_selection_keeps_usual_key() {
    // 覚えていない漢字は読めないので、Space はふだんどおり
    let mut d = Dll::new("", "fake");
    d.typ("{Henkan}");
    d.select("漢字");
    d.typ("{Space}");
    assert!(!d.text().contains("漢字") && !d.text().contains('['), "{}", d.text());
    // 変換キーは日本語オンにするだけで、選んだ文字はそのまま
    d.typ("{Muhenkan}");
    d.select("漢字");
    d.typ("{Henkan}");
    assert!(d.japanese());
    assert_eq!(d.s.selection, "漢字");
}

// ---- アプリごとの打ち始め ----

const RULES: &str = "app=WindowsTerminal.exe&title=&start=ENGLISH;app=&title=%40claude-code&start=JAPANESE;\
                     app=claude.exe&title=&start=JAPANESE";
const TERM: &str = "WindowsTerminal.exe";

#[test]
fn app_rule_applies_only_when_entering_the_app() {
    let mut d = Dll::new(RULES, "fake");
    d.enter("claude.exe", "");
    assert!(d.japanese());
    d.enter(TERM, "PowerShell");
    assert!(!d.japanese());
    // 本人が切り替えたら、同じ場所の欄の移動・フォーカスの揺れでは戻さない
    d.typ("{Ctrl+Space}");
    d.send(&["focus", "0"]);
    d.enter(TERM, "PowerShell");
    assert!(d.japanese());
    // 別のアプリへ行って戻れば、また規則から始める
    d.enter("notepad.exe", "");
    assert!(d.japanese());
    d.enter(TERM, "PowerShell");
    assert!(!d.japanese());
    assert!(!d.s.japanese, "相手にも mode が届く");
}

#[test]
fn taskbar_and_search_do_not_count_as_leaving_the_app() {
    let mut d = Dll::new(RULES, "fake");
    d.enter("windowsterminal.exe", "PowerShell");
    d.typ("{Ctrl+Space}");
    d.enter("explorer.exe", "");
    d.enter("searchhost.exe", "検索");
    d.enter("windowsterminal.exe", "PowerShell");
    assert!(d.japanese());
    // フォルダーの窓はふつうのアプリとして数える
    d.enter("explorer.exe", "ダウンロード");
    d.enter("windowsterminal.exe", "PowerShell");
    assert!(!d.japanese());
}

#[test]
fn title_change_switches_inside_terminal() {
    let mut d = Dll::new(RULES, "fake");
    d.enter(TERM, "PowerShell");
    assert!(!d.japanese());
    d.send(&["title", "✳ Claude Code"]);
    assert!(d.japanese());
    d.typ("{Ctrl+Space}");
    // 作業中の記号が回っても、同じ規則のままなので触らない
    d.send(&["title", "◐ kanade-ime"]);
    d.send(&["title", "◑ kanade-ime"]);
    assert!(!d.japanese());
    d.send(&["title", "PowerShell"]);
    d.send(&["title", "✳ kanade-ime"]);
    assert!(d.japanese());
    d.send(&["title", "PowerShell"]);
    assert!(!d.japanese());
    // 裏のウィンドウのタイトルは見ない
    d.send(&["focus", "0"]);
    d.send(&["title", "✳ kanade-ime"]);
    assert!(!d.japanese());
}

#[test]
fn late_title_yields_to_toggle_key() {
    let mut d = Dll::new(RULES, "fake");
    d.enter(TERM, "PowerShell");
    d.send(&["title", "✳ x", "late"]);
    // 次が切り替えのキーなら、見えていた英字から切り替える
    d.typ("{Ctrl+Space}");
    assert!(d.japanese());
    d.enter("notepad.exe", "");
    d.enter(TERM, "PowerShell");
    d.send(&["title", "✳ x", "late"]);
    // 文字のキーなら、そろえてからその文字を打つ
    d.typ("ka");
    assert!(d.japanese());
    assert_eq!(d.text(), "[か]");
}

#[test]
fn app_rule_without_field_line_and_with_global_mode() {
    let mut d = Dll::new(RULES, "fake");
    d.host.set_start_mode("ENGLISH");
    // 規則の無いアプリは全体の設定（入るたび）
    d.enter("notepad.exe", "");
    d.typ("{Ctrl+Space}");
    d.enter("notepad.exe", "");
    assert!(!d.japanese());
    // 秘密の欄は場所を動かさない
    d.enter("claude.exe", "");
    d.typ("{Ctrl+Space}");
    d.send(&["focus", "1"]);
    d.send(&["field", "secret", "msedge.exe", ""]);
    d.enter("claude.exe", "");
    assert!(!d.japanese());
    // field を送らないフロントでは、最初のキーで全体の設定にそろえる
    d.typ("{Ctrl+Space}");
    d.send(&["focus", "1"]);
    d.typ("a");
    assert!(!d.japanese());
}

#[test]
fn fcitx_enter_switches_input_method() {
    let mut d = Dll::new(RULES, "fcitx5");
    let enter = |d: &mut Dll, app: &str, title: &str, why: &str| {
        d.s.startim = None;
        d.send(&["enter", app, title, why]);
        d.s.startim
    };
    assert_eq!(enter(&mut d, "claude.exe", "", "focus"), Some(true));
    assert_eq!(enter(&mut d, "claude.exe", "", "focus"), None);
    assert_eq!(enter(&mut d, TERM, "zsh", "focus"), Some(false));
    assert_eq!(enter(&mut d, TERM, "✳ x", "title"), Some(true));
    // 全体の「英字」は、規則の無いアプリで入力方式を英字にする
    d.host.set_start_mode("ENGLISH");
    assert_eq!(enter(&mut d, "gedit", "", "focus"), Some(false));
    assert_eq!(enter(&mut d, "gedit", "b", "title"), None);
}
