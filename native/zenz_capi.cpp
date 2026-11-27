// zenz の C の口。決まりは zenz_capi.h。中断の旗は kz_cancel・kz_clear_cancel だけが触る。

#include "zenz_capi.h"

#include "zenz_core.h"

#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

struct kz {
    kz_core::Zenz *z;
};

namespace {

std::string bytes_of(const uint8_t *p, size_t n) {
    return n == 0 ? std::string() : std::string(reinterpret_cast<const char *>(p), n);
}

// 確保できなければ kException
int put(const std::string &s, kz_bytes *out) {
    out->ptr = nullptr;
    out->len = 0;
    if (s.empty()) return kz_core::kOk;
    auto *p = static_cast<uint8_t *>(std::malloc(s.size()));
    if (!p) return kz_core::kException;
    std::memcpy(p, s.data(), s.size());
    out->ptr = p;
    out->len = s.size();
    return kz_core::kOk;
}

}  // namespace

extern "C" {

KZ_API uint32_t kz_abi_version(void) { return KZ_ABI_VERSION; }

KZ_API kz *kz_init(const uint8_t *path, size_t path_len, int32_t threads, int32_t n_ctx) {
    try {
        kz_core::Zenz *z = kz_core::init(bytes_of(path, path_len), threads, n_ctx);
        if (!z) return nullptr;
        return new kz{z};
    } catch (...) {
        return nullptr;
    }
}

KZ_API void kz_free(kz *h) {
    if (!h) return;
    kz_core::destroy(h->z);
    delete h;
}

KZ_API void kz_cancel(kz *h) {
    if (h) h->z->abort = true;
}

KZ_API void kz_clear_cancel(kz *h) {
    if (h) h->z->abort = false;
}

KZ_API void kz_set_threads(kz *h, int32_t threads) {
    if (h) kz_core::set_threads(*h->z, threads);
}

KZ_API int32_t kz_score(kz *h, const uint8_t *prompt, size_t prompt_len, const uint8_t *const *cands, const size_t *lens,
                        size_t n, float *out) {
    if (!h || (n > 0 && (!cands || !lens || !out))) return kz_core::kBadInput;
    try {
        std::vector<std::string> cs(n);
        for (size_t i = 0; i < n; i++) cs[i] = bytes_of(cands[i], lens[i]);
        std::vector<float> scores;
        int rc = kz_core::score(*h->z, bytes_of(prompt, prompt_len), cs, scores);
        if (rc == kz_core::kOk && n > 0) std::memcpy(out, scores.data(), n * sizeof(float));
        return rc;
    } catch (...) {
        return kz_core::kException;
    }
}

KZ_API int32_t kz_verify(kz *h, const uint8_t *prompt, size_t prompt_len, const uint8_t *cand, size_t cand_len,
                         kz_bytes *out) {
    if (!h || !out) return kz_core::kBadInput;
    out->ptr = nullptr;
    out->len = 0;
    try {
        std::string s;
        int rc = kz_core::verify(*h->z, bytes_of(prompt, prompt_len), bytes_of(cand, cand_len), s);
        return rc == kz_core::kOk ? put(s, out) : rc;
    } catch (...) {
        return kz_core::kException;
    }
}

KZ_API int32_t kz_greedy(kz *h, const uint8_t *prompt, size_t prompt_len, int32_t max_tokens, kz_bytes *out) {
    if (!h || !out) return kz_core::kBadInput;
    out->ptr = nullptr;
    out->len = 0;
    try {
        std::string s;
        int rc = kz_core::greedy(*h->z, bytes_of(prompt, prompt_len), max_tokens, s);
        return rc == kz_core::kOk ? put(s, out) : rc;
    } catch (...) {
        return kz_core::kException;
    }
}

KZ_API void kz_bytes_free(kz_bytes bytes) { std::free(bytes.ptr); }

}  // extern "C"
