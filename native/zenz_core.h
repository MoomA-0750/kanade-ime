// zenz（llama.cpp）の推論の本体。JNI（zenz_bridge.cpp）と C の口（zenz_capi.cpp）の両方がこれを包む。
// 1つのハンドルを複数スレッドから同時に呼ばない前提（呼ぶ側で1本のスレッドに寄せる）。cancel だけは別スレッドから呼べる。
// 本体の関数は中断の旗を触らない（下ろすのは呼ぶ側。JNI は呼ぶたびに、C の口は kz_clear_cancel で仕事の頭に1回だけ）。
#pragma once

#include <llama.h>

#include <atomic>
#include <string>
#include <vector>

namespace kz_core {

struct Zenz {
    llama_model *model = nullptr;
    llama_context *ctx = nullptr;
    const llama_vocab *vocab = nullptr;
    llama_batch batch{};
    int n_ctx = 0;
    // KV キャッシュに入っているトークン列。次の入力と先頭が一致する分は計算し直さない
    std::vector<llama_token> cached;
    std::atomic<bool> abort{false};
};

// 戻り値の決まり（C の口と同じ）: 0 成功、1 中断、負 失敗
constexpr int kOk = 0;
constexpr int kInterrupted = 1;
constexpr int kBadInput = -1;     // プロンプトが空になった・文脈の長さを超えた
constexpr int kDecodeFailed = -2; // llama_decode が中断以外で失敗した
constexpr int kException = -3;    // C++ の例外（C の口だけが返す）

// 読めなければ nullptr
Zenz *init(const std::string &path, int threads, int n_ctx);
void destroy(Zenz *z);
void set_threads(Zenz &z, int threads);

// prompt に続けて各候補を出力したときの対数確率の和（文末記号まで含む）。収まらない候補は -INFINITY
int score(Zenz &z, const std::string &prompt, const std::vector<std::string> &candidates, std::vector<float> &out);
// Zenzai の検証。out の先頭のバイトが 0 なら合格、1 ならずれた位置までの表記＋モデルが選んだトークンの UTF-8 が続く
int verify(Zenz &z, const std::string &prompt, const std::string &candidate, std::string &out);
// prompt に続けて文末記号まで貪欲に生成した UTF-8
int greedy(Zenz &z, const std::string &prompt, int max_tokens, std::string &out);

}  // namespace kz_core
