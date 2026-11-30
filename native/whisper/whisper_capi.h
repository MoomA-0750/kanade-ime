/* whisper の C の口（Rust の kanade-asr が libloading で開く。docs/RUST-PHASE3B-DESIGN.md 1 章「whisper」）。
 * 本体は whisper_core.cpp で、JNI（whisper_bridge.cpp）と共有する。
 *
 * 決まり:
 * - 1つのハンドルを複数スレッドから同時に呼ばない。kw_cancel だけはどのスレッドからでも呼べる
 * - 中断の旗は kw_cancel で上げ、kw_transcribe の頭で下ろす
 * - 戻り値: 0 成功、1 中断か失敗（whisper_full が 0 以外）、負 引数の誤り・例外
 * - 出力のバイト列（UTF-8）はライブラリが確保し、kw_bytes_free で返す。長さ 0 のときは ptr が NULL
 * - 版（kw_abi_version）は口の形を変えたら上げる
 */
#ifndef KANADE_WHISPER_CAPI_H
#define KANADE_WHISPER_CAPI_H

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#define KW_API __declspec(dllexport)
#else
#define KW_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define KW_ABI_VERSION 1

typedef struct kw kw;

typedef struct kw_bytes {
    uint8_t *ptr;
    size_t len;
} kw_bytes;

KW_API uint32_t kw_abi_version(void);
/* path は UTF-8（終わりの NUL は要らない）。threads が 1 未満なら 1。読めなければ NULL */
KW_API kw *kw_init(const uint8_t *path, size_t path_len, int32_t threads);
KW_API void kw_free(kw *w);
KW_API void kw_cancel(kw *w);
/* 16kHz・モノラル・-1〜1 の音声を文字にする。language（空なら ja）・prompt（空なら手本なし）は UTF-8。
   戻り値: 0 成功（out は空なら ptr が NULL）・1 中断か失敗・-1 引数の誤り（n が INT_MAX を超えるときも）・-2 例外か確保の失敗 */
KW_API int32_t kw_transcribe(kw *w, const float *pcm, size_t n, const uint8_t *language, size_t language_len,
                             const uint8_t *prompt, size_t prompt_len, kw_bytes *out);
KW_API void kw_bytes_free(kw_bytes bytes);

#ifdef __cplusplus
}
#endif

#endif
