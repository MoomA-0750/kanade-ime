// whisper.cpp を Kotlin の WhisperNative から呼ぶための JNI（音声入力）。本体は whisper_core.cpp（Rust の C の口と共有）。
// 文字列は UTF-8 の byte[] で受け渡す。1つのハンドルを複数スレッドから同時に呼ばない（cancel だけは別スレッドから呼べる）。

#include <jni.h>

#include "whisper_core.h"

#include <string>
#include <vector>

namespace {

std::string to_string(JNIEnv *env, jbyteArray bytes) {
    if (!bytes) return {};
    jsize n = env->GetArrayLength(bytes);
    std::string s(static_cast<size_t>(n), '\0');
    env->GetByteArrayRegion(bytes, 0, n, reinterpret_cast<jbyte *>(s.data()));
    return s;
}

}  // namespace

extern "C" {

JNIEXPORT jlong JNICALL Java_dev_mooma_kanade_whisper_WhisperNative_init(JNIEnv *env, jobject, jbyteArray modelPath, jint threads) {
    return reinterpret_cast<jlong>(kw_core::init(to_string(env, modelPath), threads));
}

JNIEXPORT void JNICALL Java_dev_mooma_kanade_whisper_WhisperNative_free(JNIEnv *, jobject, jlong handle) {
    kw_core::destroy(reinterpret_cast<kw_core::Whisper *>(handle));
}

JNIEXPORT void JNICALL Java_dev_mooma_kanade_whisper_WhisperNative_cancel(JNIEnv *, jobject, jlong handle) {
    kw_core::cancel(reinterpret_cast<kw_core::Whisper *>(handle));
}

// 16kHz・モノラルの音声（-1〜1 の float）を文字にする。[prompt] は書き方の手本（句読点を付けるなど）。中断・失敗は null
JNIEXPORT jbyteArray JNICALL Java_dev_mooma_kanade_whisper_WhisperNative_transcribe(JNIEnv *env, jobject, jlong handle,
                                                                                   jfloatArray pcm, jbyteArray language,
                                                                                   jbyteArray prompt) {
    auto *w = reinterpret_cast<kw_core::Whisper *>(handle);
    jsize n = env->GetArrayLength(pcm);
    std::vector<float> samples(static_cast<size_t>(n));
    env->GetFloatArrayRegion(pcm, 0, n, samples.data());
    std::string out;
    if (!kw_core::transcribe(w, samples.data(), samples.size(), to_string(env, language), to_string(env, prompt), out)) return nullptr;
    jbyteArray result = env->NewByteArray(static_cast<jsize>(out.size()));
    env->SetByteArrayRegion(result, 0, static_cast<jsize>(out.size()), reinterpret_cast<const jbyte *>(out.data()));
    return result;
}

}  // extern "C"
