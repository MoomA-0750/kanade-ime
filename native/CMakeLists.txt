# zenz（llama.cpp）を JNI と C の口から呼ぶための共有ライブラリ libkanade_zenz.so。
# 本体 zenz_core.cpp を、JNI（zenz_bridge.cpp、Kotlin）と C の口（zenz_capi.cpp、Rust の kanade-lm）が包む。
# Android（Gradle の externalNativeBuild）と、手元の評価用のホスト向けビルド（scripts/build-host-zenz.sh）の両方でこれを使う。
cmake_minimum_required(VERSION 3.22)
project(kanade_zenz CXX C)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# llama.cpp は静的ライブラリとして取り込み、1つの .so にまとめる
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_COMMON OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_TOOLS OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_SERVER OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_APP OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_UI OFF CACHE BOOL "" FORCE)
set(LLAMA_OPENSSL OFF CACHE BOOL "" FORCE)
set(GGML_OPENMP OFF CACHE BOOL "" FORCE)
if (APPLE)
    # macOS: GPU（Metal）は使わず CPU で動かす（zenz は小さいモデルで、Metal の初期化のほうが重い。whisper も同じ形にそろえる）
    set(GGML_METAL OFF CACHE BOOL "" FORCE)
endif()
if (ANDROID)
    set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
    if (ANDROID_ABI STREQUAL "arm64-v8a")
        # 内積命令（dotprod）と半精度を使う（Fold 7 の Snapdragon 8 Elite など）。dotprod の無い CPU（Pixel 3 の Snapdragon 845 など。
        # /proc/cpuinfo に asimddp が無い）では落ちるので、KANADE_ARM_BASELINE で armv8-a だけの版（libkanade_zenz_v80.so、
        # native-zenz-v80 のモジュール）も作り、アプリが CPU を見てどちらを読むか選ぶ
        if (KANADE_ARM_BASELINE)
            set(GGML_CPU_ARM_ARCH "armv8-a" CACHE STRING "" FORCE)
        else()
            set(GGML_CPU_ARM_ARCH "armv8.2-a+dotprod+fp16" CACHE STRING "" FORCE)
        endif()
    endif()
endif()
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
if (MSVC)
    # VC++ のランタイムを静的に組み込む。JDK（JBR）が古い msvcp140.dll を同梱していて、新しい MSVC でビルドしたものが
    # それを使うと std::mutex で落ちる（MSVC 17.10 以降の変更）
    set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)
endif()

add_subdirectory(${CMAKE_CURRENT_SOURCE_DIR}/../third_party/llama.cpp llama.cpp EXCLUDE_FROM_ALL)

find_package(JNI QUIET)
add_library(kanade_zenz SHARED zenz_core.cpp zenz_bridge.cpp zenz_capi.cpp)
if (KANADE_ARM_BASELINE)
    set_target_properties(kanade_zenz PROPERTIES OUTPUT_NAME kanade_zenz_v80)
endif()
target_link_libraries(kanade_zenz PRIVATE llama)
if (ANDROID)
    target_link_libraries(kanade_zenz PRIVATE log)
    # 16KB ページの端末（Android 15 以降）でも読めるようにする
    target_link_options(kanade_zenz PRIVATE "-Wl,-z,max-page-size=16384")
elseif (KANADE_JNI_INCLUDE)
    # Windows（to-fu）: JDK に JNI のヘッダーがないので、手元から送ったものを使う（scripts/win.sh zenz）
    target_include_directories(kanade_zenz PRIVATE ${KANADE_JNI_INCLUDE} ${KANADE_JNI_INCLUDE}/win32)
elseif (JNI_FOUND)
    target_include_directories(kanade_zenz PRIVATE ${JNI_INCLUDE_DIRS})
endif()
if (MSVC)
    # Windows 版（desktop のエンジン）。DLL は書き出した関数（JNIEXPORT・KZ_API）しか外へ出さないので、記号を隠す指定は要らない
    target_compile_options(kanade_zenz PRIVATE /O2 /utf-8)
else()
    target_compile_options(kanade_zenz PRIVATE -O3)
    # whisper の .so も ggml を持つので、静的に取り込んだ記号は外へ出さない
    if (APPLE)
        # macOS の ld には --exclude-libs がないので、JNI の関数と C の口（kz_*）だけを外へ出す
        target_link_options(kanade_zenz PRIVATE "-Wl,-exported_symbol,_Java_*" "-Wl,-exported_symbol,_kz_*")
    else()
        target_link_options(kanade_zenz PRIVATE "-Wl,--exclude-libs,ALL")
    endif()
endif()
