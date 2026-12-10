//! 音声入力の差し込み（設計 docs/RUST-PHASE3B-DESIGN.md 2 章）。`Core` が `VoiceHost` を実装し、
//! VoiceSession は host の錠の中で `&mut Core` を受ける。結果は裏のスレッドから [`crate::Host::voice_event`] で入る

use crate::host::{reply, same, Client};
use crate::protocol;
use crate::state::Core;
use kanade_engine::ImeCommand;
use kanade_text::{u16s, U16String};
use kanade_voice::earcon::Kind;
use kanade_voice::VoiceHost;
use std::sync::Arc;

/// 録音キー（Windows の DLL から F12 がキーとして届く。Android 版と同じ）
pub const VOICE_KEY: i32 = 0x7B;

/// 相手を取ってから録音を始めるまでがこれより長ければ、別の操作とみなして確定させない
const ORPHAN_MS: i64 = 2_000;

impl VoiceHost for Core {
    type Client = Arc<dyn Client>;

    fn same(&self, a: &Self::Client, b: &Self::Client) -> bool {
        same(a, b)
    }

    fn activate(&mut self, c: &Self::Client) {
        crate::host::activate(self, c);
    }

    fn commit_typing(&mut self, target: &Self::Client) -> Vec<ImeCommand> {
        if let Some(left) = self.orphan.take_if(|o| same(&o.taker, target)) {
            if self.voice_now() - left.at <= ORPHAN_MS {
                left.owner.send(reply(0, &[ImeCommand::Commit(left.text), ImeCommand::HideCandidates], false));
            }
        }
        if !self.engine().is_composing() {
            return Vec::new();
        }
        let owner = self.active.clone();
        let commands = Core::commit_all(self);
        match owner {
            Some(o) if !same(&o, target) => {
                o.send(reply(0, &commands, false));
                Vec::new()
            }
            _ => commands,
        }
    }

    fn is_composing(&self) -> bool {
        self.engine().is_composing()
    }

    fn left_context(&self) -> U16String {
        self.engine().left_context().to_vec()
    }

    fn set_left_context(&mut self, left: U16String) {
        Core::set_left_context(self, left);
    }

    fn log_voice(&mut self, mode: &str, model: &str, text: &str, audio_ms: i64) {
        Core::log_voice(self, mode, model, &u16s(text), audio_ms);
    }

    fn log_voice_command(&mut self, cmd: &str) {
        Core::log_voice_command(self, cmd);
    }

    fn send(&mut self, c: &Self::Client, commands: Vec<ImeCommand>) {
        c.send(reply(0, &commands, false));
    }

    fn send_action(&mut self, c: &Self::Client, kind: &str, text: Option<&str>) {
        let mut fields = vec!["c", "0", "voiceaction", kind];
        fields.extend(text);
        c.send(vec![protocol::encode(&fields), protocol::encode(&["done", "0", "0"])]);
    }

    fn indicate(&mut self, text: Option<&str>, ms: i32) {
        let Some(target) = self.active.clone() else { return };
        let ms = ms.to_string();
        let first = match text {
            None => protocol::encode(&["c", "0", "hideindicator"]),
            Some(t) => protocol::encode(&["c", "0", "indicator", t, &ms]),
        };
        target.send(vec![first, protocol::encode(&["done", "0", "0"])]);
    }

    fn publish_state(&mut self, state: &str) {
        let lines = vec![protocol::encode(&["c", "0", "voicestate", state]), protocol::encode(&["done", "0", "0"])];
        for c in &self.fcitx {
            c.send(lines.clone());
        }
    }

    fn earcon(&mut self, kind: Kind) {
        if let Some(e) = &self.earcon {
            e(kind);
        }
    }

    fn log(&mut self, line: &str) {
        if let Some(d) = &self.diag {
            d(line);
        }
    }

    fn now_ms(&self) -> i64 {
        self.voice_now()
    }
}
