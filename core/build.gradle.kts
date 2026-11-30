// 変換ロジック。Android に依存しない純 Kotlin にして、JVM で単体テストする
plugins {
    id("org.jetbrains.kotlin.jvm")
}

// app（Java 17 指定）から使うので、バイトコードは 17 に合わせる
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    testImplementation(kotlin("test"))
}

tasks.test {
    useJUnitPlatform()
    // 効果音を WAV に書き出して測るとき: ./gradlew :core:test -Pkanade.earconDir=<フォルダ>
    (project.findProperty("kanade.earconDir") as String?)?.let { systemProperty("kanade.earconDir", it) }
}

// 見本（testdata/voice・testdata/settings）の録り直しはこのタスクだけで行う（`kanade.record` を付ける）。
// ふだんの test では KANADE_RECORD が残っていると試験が失敗する（見本を書き直して合格にしない）
val recordVectors by tasks.registering(Test::class) {
    group = "kanade"
    description = "見本を録り直す"
    testClassesDirs = sourceSets["test"].output.classesDirs
    classpath = sourceSets["test"].runtimeClasspath
    useJUnitPlatform()
    systemProperty("kanade.record", "1")
    filter {
        includeTestsMatching("*VoiceVectorsTest")
    }
    outputs.upToDateWhen { false }
}
