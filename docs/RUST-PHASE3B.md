# Rust フェーズ 3b（音声）の今の状態

設計は docs/RUST-PHASE3B-DESIGN.md。ここは進んだ分の記録（今の状態に書き換える）。

## 宿題 (5) sherpa-probe（済。2026-12-01）
- sherpa-onnx 1.13.8 の C API を libloading で開き、ReazonSpeech の wav 2 つを Kotlin と同じ文字にできた（Linux・mac M1）。詳細と配布物の大きさは decisions.md 2026-12-01
- 流し方: `.cache/sherpa-capi` に配布物を展開し（取り方は decisions.md の版・sha256）、
  `cargo build --release -p kanade-tool --features sherpa-probe` のあと
  `LD_LIBRARY_PATH=<lib のフォルダ> kanade-tool sherpa-probe <libsherpa-onnx-c-api.so> <reazon のフォルダ> <wav>…`
- 残り: Windows（to-fu）、cpal のマイクの mac の試し（本人が Mac の前にいる時）
