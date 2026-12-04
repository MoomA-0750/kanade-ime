# fcitx5 のアドオン（Linux 版の入口）。キーをエンジン（desktop、常駐する JVM）へソケットで送り、返ってきた命令で
# 入力中の文字・確定・候補の窓を書く。Windows 版の TSF の DLL（windows/tsf）と同じ役目で、同じやりとり（docs/WINDOWS-PROTOCOL.md）
cmake_minimum_required(VERSION 3.16)
project(fcitx5-kanade VERSION 0.1 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Fcitx5Core REQUIRED)
include(FeatureSummary)
include(GNUInstallDirs)

add_library(kanade MODULE src/kanade.cpp src/keymap.cpp src/protocol.cpp)
target_link_libraries(kanade PRIVATE Fcitx5::Core)
set_target_properties(kanade PROPERTIES PREFIX "")
target_compile_options(kanade PRIVATE -O2 -Wall)
target_compile_definitions(kanade PRIVATE KANADE_LOCALEDIR="${CMAKE_INSTALL_FULL_LOCALEDIR}")
target_link_libraries(kanade PRIVATE ${CMAKE_DL_LIBS})

# メニュー・通知・状態の表示の日本語の訳（gettext のドメイン fcitx5-kanade）。po/ja.po を組み立てで .mo にする（msgfmt が要る）。
# 組んだ場所の locale/ja/LC_MESSAGES/fcitx5-kanade.mo を、配布物ではアドオンの .so の隣の locale/ へ置く
find_package(Gettext REQUIRED)
set(KANADE_MO "${CMAKE_CURRENT_BINARY_DIR}/locale/ja/LC_MESSAGES/fcitx5-kanade.mo")
add_custom_command(OUTPUT "${KANADE_MO}"
  COMMAND ${CMAKE_COMMAND} -E make_directory "${CMAKE_CURRENT_BINARY_DIR}/locale/ja/LC_MESSAGES"
  COMMAND ${GETTEXT_MSGFMT_EXECUTABLE} --check -o "${KANADE_MO}" "${CMAKE_CURRENT_SOURCE_DIR}/po/ja.po"
  DEPENDS po/ja.po)
add_custom_target(kanade-translations ALL DEPENDS "${KANADE_MO}")
install(FILES "${KANADE_MO}" DESTINATION "${CMAKE_INSTALL_LOCALEDIR}/ja/LC_MESSAGES")

install(TARGETS kanade DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
install(FILES kanade-addon.conf RENAME kanade.conf DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/addon")
install(FILES kanade.conf DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/inputmethod")
