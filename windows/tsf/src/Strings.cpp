#include "Strings.h"

#include "Globals.h"

namespace kanade {

namespace {

// 指定した言語の STRINGTABLE から1つ読む（無ければ空）。LoadStringW はスレッドの言語で選ぶので使わない
std::wstring Find(UINT id, LANGID lang) {
    HRSRC res = FindResourceExW(g_module, RT_STRING, MAKEINTRESOURCEW(id / 16 + 1), lang);
    if (!res) return {};
    HGLOBAL data = LoadResource(g_module, res);
    auto p = static_cast<const WCHAR*>(data ? LockResource(data) : nullptr);
    if (!p) return {};
    // 1つの塊に16個。それぞれ「長さ（文字数）・文字」の順に並ぶ
    for (UINT i = 0; i < (id & 15); ++i) p += 1 + *p;
    return std::wstring(p + 1, *p);
}

}  // namespace

std::wstring UiString(UINT id) {
    constexpr LANGID kEnglish = MAKELANGID(LANG_ENGLISH, SUBLANG_ENGLISH_US);
    if (PRIMARYLANGID(GetUserDefaultUILanguage()) == LANG_JAPANESE) {
        std::wstring ja = Find(id, MAKELANGID(LANG_JAPANESE, SUBLANG_DEFAULT));
        if (!ja.empty()) return ja;
    }
    return Find(id, kEnglish);
}

}  // namespace kanade
