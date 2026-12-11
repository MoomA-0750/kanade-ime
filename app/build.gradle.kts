import java.util.zip.GZIPOutputStream

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

/** ネイティブをビルドする ABI。既定は arm64 だけ（APK を小さくする） */
val kanadeAbis = (findProperty("kanade.abis") as String? ?: "arm64-v8a").split(',').map { it.trim() }

// 辞書（Mozc から変換）と zenz のモデルは、リポジトリに入れずビルド時にそろえて assets に入れる。
// 取得物は .cache/ に置き、2回目以降は取得も変換もしない
val kanadeAssetsDir = layout.buildDirectory.dir("generated/kanadeAssets")
val prepareKanadeAssets by tasks.registering(JavaExec::class) {
    group = "kanade"
    description = "辞書・モデル・評価セットを assets 用にそろえる"
    val dictool = project(":dictool")
    dependsOn(dictool.tasks.named("jar"))
    classpath = dictool.extensions.getByType<JavaPluginExtension>().sourceSets.getByName("main").runtimeClasspath
    mainClass.set("dev.mooma.kanade.dictool.MainKt")
    maxHeapSize = "3g"
    val cache = rootProject.file(".cache")
    val out = kanadeAssetsDir.get().asFile
    args("assets", cache.absolutePath, out.absolutePath)
    outputs.dir(out)
    inputs.property("dictool", dictool.file("src/main/kotlin/dev/mooma/kanade/dictool/Main.kt").readText().hashCode())
    inputs.file(rootProject.file("docs/USAGE.md"))
    inputs.file(rootProject.file("docs/USAGE.en.md"))
    inputs.file(rootProject.file("eval/daily.tsv"))
    inputs.file(rootProject.file("eval/daily2.tsv"))
    doLast {
        rootProject.file("eval/daily.tsv").copyTo(File(out, "eval-daily.tsv"), overwrite = true)
        rootProject.file("eval/daily2.tsv").copyTo(File(out, "eval-daily2.tsv"), overwrite = true)
        rootProject.file("docs/USAGE.md").copyTo(File(out, "usage.md"), overwrite = true)
        // 英語で表示しているときの使い方
        rootProject.file("docs/USAGE.en.md").copyTo(File(out, "usage.en.md"), overwrite = true)
        // 音声認識の速さを端末で測るための見本（to-fu の Windows の音声合成で作った 8.8 秒の日本語）
        rootProject.file("eval/voice-sample-ja.wav").copyTo(File(out, "voice-sample-ja.wav"), overwrite = true)
        // 辞書と接続行列はよく縮む（37MB→16MB、14MB→2MB）ので gzip で入れ、初回にアプリ内へ展開して mmap する。
        // 拡張子を .gz にすると AGP が assets をまとめるときに勝手に展開してしまうので、.kgz にする
        for (name in listOf("system.kdic", "reverse.kdic", "connection.kcon")) {
            val src = File(out, name)
            GZIPOutputStream(File(out, "$name.kgz").outputStream().buffered(), 1 shl 16).use { gz ->
                src.inputStream().use { it.copyTo(gz) }
            }
            src.delete()
        }
    }
}

android {
    namespace = "dev.mooma.kanade"
    compileSdk = 36
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "dev.mooma.kanade"
        minSdk = 29
        targetSdk = 36
        versionCode = 13
        versionName = "0.4.3"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            // 既定は実機（Fold 7）の arm64 だけ。to-fu のエミュレータで試すときは -Pkanade.abis=arm64-v8a,x86_64
            abiFilters += kanadeAbis
        }
        externalNativeBuild {
            cmake {
                arguments += listOf("-DANDROID_STL=c++_static", "-DCMAKE_BUILD_TYPE=Release")
            }
        }
    }

    externalNativeBuild {
        cmake {
            path = file("../native/CMakeLists.txt")
            version = "3.31.6"
        }
    }

    sourceSets {
        getByName("main").assets.srcDir(kanadeAssetsDir)
    }

    packaging {
        // ネイティブ（特に sherpa-onnx の 24MB）を APK の中で圧縮する。入れるときに展開されるので、APK の受け渡しが軽くなる
        jniLibs.useLegacyPackaging = true
    }

    lint {
        // 画面の文言の訳の抜け・差し込みの食い違いは誤りにする（SPEC 1-3）。前からある指摘は baseline に入れ、新しいものだけを見る
        error += setOf("MissingTranslation", "ExtraTranslation", "MissingQuantity", "StringFormatInvalid", "StringFormatCount", "StringFormatMatches")
        baseline = file("lint-baseline.xml")
    }

    androidResources {
        // 圧縮せずに入れ、辞書は APK から直接 mmap する
        noCompress += listOf("kpos", "gguf", "kgz")
        // zenz は Android では small（zenz-small.gguf）を使う。xsmall の zenz.gguf は PC 版の組み立てと試験の分なので APK に入れない。
        // ignoreAssetsPattern は既定の一覧を置き換えるので、既定の分も並べる
        ignoreAssetsPattern = "!.svn:!.git:!.ds_store:!*.scc:.*:<dir>_*:!CVS:!thumbs.db:!picasa.ini:!*~:!zenz.gguf"
    }

    buildTypes {
        release {
            // 設定画面の Compose を入れてコードが大きくなったので、R8 で要るものだけにする（APK が軽く、起動も速い）
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // 当面ローカルでしか配らないので、debug 鍵で署名して入れられるようにする
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    buildFeatures {
        compose = true
    }

    // 単体試験（分ける判定など、android の部品を使わない決まり）。android.graphics.Rect などは中身の無い既定値で通す
    testOptions {
        unitTests.isReturnDefaultValues = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

tasks.named("preBuild") { dependsOn(prepareKanadeAssets) }

dependencies {
    testImplementation(kotlin("test"))
    // 端末の上の試験（クリップボードの保存など、android の部品が要るもの）
    androidTestImplementation(kotlin("test"))
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    implementation(project(":core"))
    implementation(project(":zenz"))
    implementation(project(":whisper"))
    implementation(project(":native-whisper"))
    // dotprod の無い arm64 の CPU 向けの zenz と whisper（NativeLibs が CPU を見て選ぶ）
    implementation(project(":native-zenz-v80"))
    implementation(project(":native-whisper-v80"))
    // 話しながら文字が出る音声認識（ReazonSpeech）に使う sherpa-onnx。prepareKanadeAssets が .cache/ へ取得する
    implementation(files(rootProject.file(".cache/sherpa-aar/sherpa-onnx-static-link-onnxruntime-1.13.8.aar")))

    // 設定画面（Jetpack Compose、Material 3 Expressive）。Expressive の部品は material3 1.5 の alpha でだけ公開されている。
    // 1.5.0-alpha19 以降は compileSdk 37・AGP 9.1 が要るので、それより前で止める
    implementation(platform("androidx.compose:compose-bom:2026.06.01"))
    implementation("androidx.compose.material3:material3:1.5.0-alpha18")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.0")
    // 折りたたみの折り目の位置と開き具合（画面キーボードを折り目で分ける・折り目まで伸ばす）
    implementation("androidx.window:window:1.5.1")
    // 折り曲げる・広げるときの並びの移り変わり（ばね）
    implementation("androidx.dynamicanimation:dynamicanimation:1.1.0")
}
