// zenz を Kotlin の ZenzNative から呼ぶための JNI。本体は zenz_core.cpp で、ここは包むだけ。
// 文字列は Kotlin 側で UTF-8 の byte[] にして渡す（JNI の modified UTF-8 を避ける）。
// 中断の旗は、Kotlin の動きを変えないよう、呼ぶたびに頭で下ろす（C の口 zenz_capi.cpp は下ろさない）。
// 中断・失敗はどちらも null を返す（Kotlin の決まり）。

#include <jni.h>

#include "zenz_core.h"

#include <string>
#include <vector>

namespace {

kz_core::Zenz *of(jlong handle) { return reinterpret_cast<kz_core::Zenz *>(handle); }

std::string to_string(JNIEnv *env, jbyteArray bytes) {
    jsize n = env->GetArrayLength(bytes);
    std::string s(static_cast<size_t>(n), '\0');
    env->GetByteArrayRegion(bytes, 0, n, reinterpret_cast<jbyte *>(s.data()));
    return s;
}

jbyteArray to_bytes(JNIEnv *env, const std::string &s) {
    jbyteArray result = env->NewByteArray(static_cast<jsize>(s.size()));
    env->SetByteArrayRegion(result, 0, static_cast<jsize>(s.size()), reinterpret_cast<const jbyte *>(s.data()));
    return result;
}

}  // namespace

extern "C" {

JNIEXPORT jlong JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_init(JNIEnv *env, jobject, jbyteArray modelPath,
                                                                  jint threads, jint nCtx) {
    return reinterpret_cast<jlong>(kz_core::init(to_string(env, modelPath), threads, nCtx));
}

JNIEXPORT void JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_free(JNIEnv *, jobject, jlong handle) {
    kz_core::destroy(of(handle));
}

JNIEXPORT void JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_cancel(JNIEnv *, jobject, jlong handle) {
    auto *z = of(handle);
    if (z) z->abort = true;
}

// prompt に続けて各候補を出力したときの対数確率の和（文末記号まで含む）。中断されたら null。
JNIEXPORT jfloatArray JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_score(JNIEnv *env, jobject, jlong handle,
                                                                         jbyteArray promptBytes,
                                                                         jobjectArray candidates) {
    auto *z = of(handle);
    z->abort = false;
    jsize n = env->GetArrayLength(candidates);
    std::vector<std::string> cands(static_cast<size_t>(n));
    for (jsize c = 0; c < n; c++) {
        auto bytes = static_cast<jbyteArray>(env->GetObjectArrayElement(candidates, c));
        cands[c] = to_string(env, bytes);
        env->DeleteLocalRef(bytes);
    }
    std::vector<float> scores;
    if (kz_core::score(*z, to_string(env, promptBytes), cands, scores) != kz_core::kOk) return nullptr;
    jfloatArray result = env->NewFloatArray(n);
    env->SetFloatArrayRegion(result, 0, n, scores.data());
    return result;
}

// Zenzai の検証。戻り値の先頭のバイトが 0 なら最後（文末記号）まで一致した、またはモデルが途中で文を終えたがった。
// 1 なら、ずれた位置までの candidate の表記＋モデルが選んだトークンの UTF-8 が続く。中断・失敗なら null。
JNIEXPORT jbyteArray JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_verify(JNIEnv *env, jobject, jlong handle,
                                                                          jbyteArray promptBytes, jbyteArray candidateBytes) {
    auto *z = of(handle);
    z->abort = false;
    std::string out;
    if (kz_core::verify(*z, to_string(env, promptBytes), to_string(env, candidateBytes), out) != kz_core::kOk) return nullptr;
    return to_bytes(env, out);
}

JNIEXPORT void JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_setThreads(JNIEnv *, jobject, jlong handle, jint threads) {
    auto *z = of(handle);
    if (z) kz_core::set_threads(*z, threads);
}

// prompt に続けて文末記号まで貪欲に生成した UTF-8 のバイト列。中断されたら null。
JNIEXPORT jbyteArray JNICALL Java_dev_mooma_kanade_zenz_ZenzNative_greedy(JNIEnv *env, jobject, jlong handle,
                                                                         jbyteArray promptBytes, jint maxTokens) {
    auto *z = of(handle);
    z->abort = false;
    std::string out;
    if (kz_core::greedy(*z, to_string(env, promptBytes), maxTokens, out) != kz_core::kOk) return nullptr;
    return to_bytes(env, out);
}

}  // extern "C"
