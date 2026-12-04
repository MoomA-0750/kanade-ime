#include "i18n.h"

#include <QCoreApplication>
#include <QLibraryInfo>
#include <QLocale>
#include <QTranslator>

namespace i18n {

bool prefersJapanese(const QStringList &uiLanguages)
{
    // 一番目だけを見る（英語のあとに日本語を並べた人には英語。訳の無い英語のロケールで日本語に落ちないように）
    return !uiLanguages.isEmpty() && uiLanguages.first().startsWith("ja");
}

bool prefersJapanese() { return prefersJapanese(QLocale::system().uiLanguages()); }

bool install(QCoreApplication *app)
{
    if (!prefersJapanese()) return false;
    auto *own = new QTranslator(app);
    if (!own->load(QStringLiteral(":/i18n/kanade-settings_ja.qm"))) {
        delete own;
        return false;
    }
    QCoreApplication::installTranslator(own);
    // ファイルを選ぶ窓などの Qt の部品の訳（qt6-qttranslations などが入っていれば）
    auto *qt = new QTranslator(app);
    if (qt->load(QLocale(QLocale::Japanese), "qt", "_", QLibraryInfo::path(QLibraryInfo::TranslationsPath)))
        QCoreApplication::installTranslator(qt);
    else
        delete qt;
    return true;
}

}  // namespace i18n
