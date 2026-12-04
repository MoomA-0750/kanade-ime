// 表示の言語。OS の言語（LANGUAGE・LC_ALL・LC_MESSAGES・LANG。QLocale::system の一番目）が日本語なら日本語の訳を入れ、ほかは英語の原文のまま。
// 訳は i18n/kanade-settings_ja.ts（組み立てで .qm にして :/i18n に埋める）。設定の ui_language は見ない
#pragma once

#include <QStringList>

class QCoreApplication;

namespace i18n {
// uiLanguages は QLocale::system().uiLanguages() と同じ形（"ja-JP", "en-US" など）
bool prefersJapanese(const QStringList &uiLanguages);
bool prefersJapanese();
// 日本語なら訳（Kanade と Qt の標準の部品の分）を app に入れる。入れたら true
bool install(QCoreApplication *app);
}  // namespace i18n
