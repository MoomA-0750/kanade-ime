// whisper.cpp の本体。決まりは whisper_core.h

#include "whisper_core.h"

#include <cstdio>
#include <cstdlib>

#ifdef __ANDROID__
#include <android/log.h>
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, "KanadeWhisper", __VA_ARGS__)
#else
#define LOGE(...) (std::fprintf(stderr, __VA_ARGS__), std::fputc('\n', stderr))
#endif

namespace {

void quiet_log(ggml_log_level level, const char *text, void *) {
    if (level == GGML_LOG_LEVEL_ERROR) LOGE("%s", text);
}

}  // namespace

namespace kw_core {

Whisper *init(const std::string &path, int threads) {
    whisper_log_set(quiet_log, nullptr);
    auto cparams = whisper_context_default_params();
    cparams.use_gpu = false;
    whisper_context *ctx = whisper_init_from_file_with_params(path.c_str(), cparams);
    if (!ctx) {
        LOGE("model load failed: %s", path.c_str());
        return nullptr;
    }
    auto *w = new Whisper();
    w->ctx = ctx;
    w->threads = threads;
    return w;
}

void destroy(Whisper *w) {
    if (!w) return;
    whisper_free(w->ctx);
    delete w;
}

void cancel(Whisper *w) {
    if (w) w->abort = true;
}

bool transcribe(Whisper *w, const float *pcm, size_t n, const std::string &language, const std::string &prompt, std::string &out) {
    w->abort = false;
    auto params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    params.n_threads = w->threads;
    params.language = language.empty() ? "ja" : language.c_str();
    params.translate = false;
    params.no_context = true;
    params.no_timestamps = true;
    params.print_progress = false;
    params.print_realtime = false;
    params.print_special = false;
    params.print_timestamps = false;
    params.suppress_nst = true;
    // エンコーダは既定で 30 秒の窓を丸ごと計算する。短い音声なら窓を音声の長さまで縮めると何倍も速い
    // （1 秒 = 50 フレーム。少し余裕を足す）。環境変数 KANADE_FULL_CTX があれば縮めない（比べるため）
    if (!std::getenv("KANADE_FULL_CTX")) {
        int frames = static_cast<int>(n / 320) + 64;
        if (frames < 1500) params.audio_ctx = frames;
    }
    params.initial_prompt = prompt.empty() ? nullptr : prompt.c_str();
    params.abort_callback = [](void *data) { return static_cast<Whisper *>(data)->abort.load(); };
    params.abort_callback_user_data = w;

    if (whisper_full(w->ctx, params, pcm, static_cast<int>(n)) != 0) return false;
    out.clear();
    int segments = whisper_full_n_segments(w->ctx);
    for (int i = 0; i < segments; i++) {
        // 話していない区間（無音・雑音）から出た文は捨てる（whisper は無音から「ご視聴ありがとうございました」などを作りやすい）
        if (whisper_full_get_segment_no_speech_prob(w->ctx, i) > 0.6f) continue;
        out += whisper_full_get_segment_text(w->ctx, i);
    }
    return true;
}

}  // namespace kw_core
