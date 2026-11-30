#!/bin/bash
# 聞き続けるモードの通し: Kotlin（実時間）と Rust（--fast・実時間）を比べる
cd "$(dirname "$0")/.."
export JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1
L=$(dirname $(find .cache/sherpa-capi -name 'libsherpa-onnx-c-api.so' | head -1))
export KANADE_SHERPA_LIB=$PWD/$L/libsherpa-onnx-c-api.so LD_LIBRARY_PATH=$PWD/$L KANADE_WHISPER_LIB=$PWD/.cache/host-whisper/libkanade_whisper.so
out=.cache/listen-cmp; mkdir -p $out
for w in eval/voice-sample-ja.wav .cache/voice-commands-ja.wav .cache/voice-commands2-ja.wav; do
  n=$(basename $w .wav)
  [ -f "$w" ] || { echo "$n 飛ばした（wav が無い）"; continue; }
  JAVA_OPTS="-Dkanade.native=$PWD/.cache/host-whisper -Dkanade.voiceFinal=whisper-small" desktop/build/install/kanade-engine/bin/kanade-engine voice --data .cache/models --listen $w 40000 2>$out/$n.kt.err | grep -v '^$' > $out/$n.kt
  rust/target/release/kanade-engine --data .cache/models voice --model whisper-small --listen $w 120000 --fast 2>$out/$n.fast.err > $out/$n.fast
  rust/target/release/kanade-engine --data .cache/models voice --model whisper-small --listen $w 40000 2>$out/$n.rt.err > $out/$n.rt
  for k in fast rt; do if cmp -s $out/$n.kt $out/$n.$k; then echo "$n $k 一致"; else echo "$n $k 違い"; diff $out/$n.kt $out/$n.$k; fi; done
done
