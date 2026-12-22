plugins {
    id("com.android.application")
    kotlin("plugin.compose")
}
android {
    namespace = "app.caral"
    compileSdk = 37
    defaultConfig {
        applicationId = "app.caral"
        minSdk = 26
        targetSdk = 36
        versionCode = 4
        versionName = "1.1.0"
        // M0 只打 arm64（真机与 Apple 芯片上的模拟器）
        ndk { abiFilters += listOf("arm64-v8a") }
    }
    buildFeatures { compose = true; buildConfig = true }
    // 界面语言只有英文和简体中文（自带语言包）：依赖库里其他语言的系统文案不打包
    androidResources { localeFilters += listOf("en", "zh-rCN", "zh-rHK", "zh-rTW") }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // mihomo 内核以 libmihomo.so 的名义放在原生库目录里，安装时必须解压出来才能执行
    packaging { jniLibs { useLegacyPackaging = true } }
    buildTypes {
        release {
            // R8：压缩、优化代码并去掉用不到的资源（未开启时 Compose 与 Kotlin 库全量打包，dex 约 23MB）。
            // JNA / UniFFI 绑定依赖反射，保留规则见 proguard-rules.pro
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // 发布版不可调试；沿用之前各版本的签名，老用户才能直接覆盖升级
            signingConfig = signingConfigs.getByName("debug")
        }
    }
}
dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.06.01"))
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.0")
    implementation("androidx.core:core-ktx:1.19.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // UniFFI 生成的 Kotlin 绑定通过 JNA 调用 libcaral_ffi.so
    implementation("net.java.dev.jna:jna:5.17.0@aar")
}
