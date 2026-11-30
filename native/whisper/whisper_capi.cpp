// whisper の C の口。決まりは whisper_capi.h

#include "whisper_capi.h"

#include "whisper_core.h"

#include <climits>
#include <cstdlib>
#include <cstring>
#include <string>

struct kw {
    kw_core::Whisper *w;
};

namespace {

std::string bytes_of(const uint8_t *p, size_t n) {
    return n == 0 || !p ? std::string() : std::string(reinterpret_cast<const char *>(p), n);
}

constexpr int32_t kOk = 0;
constexpr int32_t kFailed = 1;
constexpr int32_t kBadInput = -1;
constexpr int32_t kException = -2;

}  // namespace

extern "C" {

KW_API uint32_t kw_abi_version(void) { return KW_ABI_VERSION; }

KW_API kw *kw_init(const uint8_t *path, size_t path_len, int32_t threads) {
    try {
        kw_core::Whisper *w = kw_core::init(bytes_of(path, path_len), threads < 1 ? 1 : threads);
        if (!w) return nullptr;
        return new kw{w};
    } catch (...) {
        return nullptr;
    }
}

KW_API void kw_free(kw *h) {
    if (!h) return;
    kw_core::destroy(h->w);
    delete h;
}

KW_API void kw_cancel(kw *h) {
    if (h) kw_core::cancel(h->w);
}

KW_API int32_t kw_transcribe(kw *h, const float *pcm, size_t n, const uint8_t *language, size_t language_len,
                             const uint8_t *prompt, size_t prompt_len, kw_bytes *out) {
    if (!h || !out || (n > 0 && !pcm) || n > static_cast<size_t>(INT_MAX)) return kBadInput;
    out->ptr = nullptr;
    out->len = 0;
    try {
        std::string s;
        if (!kw_core::transcribe(h->w, pcm, n, bytes_of(language, language_len), bytes_of(prompt, prompt_len), s)) return kFailed;
        if (s.empty()) return kOk;
        auto *p = static_cast<uint8_t *>(std::malloc(s.size()));
        if (!p) return kException;
        std::memcpy(p, s.data(), s.size());
        out->ptr = p;
        out->len = s.size();
        return kOk;
    } catch (...) {
        return kException;
    }
}

KW_API void kw_bytes_free(kw_bytes bytes) { std::free(bytes.ptr); }

}  // extern "C"
