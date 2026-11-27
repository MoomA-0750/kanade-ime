/* zenz の C の口（Rust の kanade-lm が libloading で開く。docs/RUST-PHASE2-DESIGN.md 3 章・8 章）。
 * 本体は zenz_core.cpp で、JNI（zenz_bridge.cpp）と共有する。
 *
 * 決まり:
 * - 1つのハンドルを複数スレッドから同時に呼ばない。kz_cancel だけはどのスレッドからでも呼べる
 * - 中断の旗は kz_cancel で上げ、kz_clear_cancel で下ろす。kz_clear_cancel は仕事（1回の並べ替え・直す）の頭で1回だけ呼ぶ。
 *   kz_score・kz_verify・kz_greedy は旗を下ろさない（途中で上がった旗を、次の呼び出しが消さないため）
 * - 戻り値: 0 成功、1 中断、負 失敗
 * - 出力のバイト列はライブラリが確保し、kz_bytes_free で返す。長さ 0 のときは ptr が NULL
 * - 版（kz_abi_version）は口の形を変えたら上げる
 */
#ifndef KANADE_ZENZ_CAPI_H
#define KANADE_ZENZ_CAPI_H

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#define KZ_API __declspec(dllexport)
#else
#define KZ_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define KZ_ABI_VERSION 1

typedef struct kz kz;

typedef struct kz_bytes {
    uint8_t *ptr;
    size_t len;
} kz_bytes;

KZ_API uint32_t kz_abi_version(void);
/* path は UTF-8（終わりの NUL は要らない）。読めなければ NULL */
KZ_API kz *kz_init(const uint8_t *path, size_t path_len, int32_t threads, int32_t n_ctx);
KZ_API void kz_free(kz *z);
KZ_API void kz_cancel(kz *z);
KZ_API void kz_clear_cancel(kz *z);
KZ_API void kz_set_threads(kz *z, int32_t threads);
/* prompt に続けて各候補を出力したときの対数確率の和を out[0..n) に書く（収まらない候補は -INFINITY） */
KZ_API int32_t kz_score(kz *z, const uint8_t *prompt, size_t prompt_len, const uint8_t *const *cands, const size_t *lens,
                        size_t n, float *out);
/* Zenzai の検証。out の先頭のバイトが 0 なら合格、1 ならずれた位置までの表記＋モデルが選んだトークンの UTF-8 */
KZ_API int32_t kz_verify(kz *z, const uint8_t *prompt, size_t prompt_len, const uint8_t *cand, size_t cand_len,
                         kz_bytes *out);
/* prompt に続けて文末記号まで貪欲に生成した UTF-8（max_tokens まで） */
KZ_API int32_t kz_greedy(kz *z, const uint8_t *prompt, size_t prompt_len, int32_t max_tokens, kz_bytes *out);
KZ_API void kz_bytes_free(kz_bytes bytes);

#ifdef __cplusplus
}
#endif

#endif
