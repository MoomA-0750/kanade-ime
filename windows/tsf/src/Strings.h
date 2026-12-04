// 画面に出す文字を .rc の STRINGTABLE から読む
#pragma once
#include <windows.h>

#include <string>

#include "resource.h"

namespace kanade {

// Windows の表示言語（ユーザーの UI の言語）が日本語なら日本語、ほかは英語の文字。
// DLL はいろいろなアプリのプロセスで動くので、アプリのスレッドの言語ではなくユーザーの表示言語で決める
std::wstring UiString(UINT id);

}  // namespace kanade
