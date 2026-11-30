// whisper.cpp の本体（音声入力）。JNI（whisper_bridge.cpp、Kotlin）と C の口（whisper_capi.cpp、Rust の kanade-asr）が包む。
// 1つのハンドルを複数スレッドから同時に呼ばない（cancel だけは別スレッドから呼べる）。
#ifndef KANADE_WHISPER_CORE_H
#define KANADE_WHISPER_CORE_H

#include <whisper.h>

#include <atomic>
#include <string>
#include <vector>

namespace kw_core {

struct Whisper {
    whisper_context *ctx = nullptr;
    int threads = 4;
    std::atomic<bool> abort{false};
};

// 読めなければ nullptr
Whisper *init(const std::string &path, int threads);
void destroy(Whisper *w);
void cancel(Whisper *w);
// 16kHz・モノラルの音声（-1〜1 の float）を文字にする。[prompt] は書き方の手本。中断・失敗は false。
// 中断の旗は頭で下ろす（呼ぶ前に上げた旗は効かない）
bool transcribe(Whisper *w, const float *pcm, size_t n, const std::string &language, const std::string &prompt, std::string &out);

}  // namespace kw_core

#endif
