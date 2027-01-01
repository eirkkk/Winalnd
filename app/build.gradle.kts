plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

import java.util.Properties


android {
    namespace = "com.winland.server"
    compileSdk = 34
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"

    // Keep the pinned Mesa layer byte-identical: AAPT otherwise strips ".gz"
    // and stores the asset unpacked (47 MB), breaking the runtime path.
    androidResources {
        noCompress += "gz"
    }

    defaultConfig {
        applicationId = "com.winland.server"
        minSdk = 26
        targetSdk = 34
        versionCode = 20919
        versionName = "2.9.19"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        vectorDrawables {
            useSupportLibrary = true
        }

        ndk {
            abiFilters += "arm64-v8a"
        }

    }

    signingConfigs {
        create("release") {
            val signingProps = rootProject.file("signing.properties")
            if (signingProps.exists()) {
                val props = Properties().apply { load(signingProps.inputStream()) }
                storeFile = file(rootProject.file(props.getProperty("storeFile", "winland-release.keystore")))
                storePassword = props.getProperty("storePassword")
                keyAlias = props.getProperty("keyAlias")
                keyPassword = props.getProperty("keyPassword")
            } else {
                storeFile = file("${rootProject.projectDir}/winland-release.keystore")
                storePassword = System.getenv("STORE_PASSWORD") ?: ""
                keyAlias = System.getenv("KEY_ALIAS") ?: "winland"
                keyPassword = System.getenv("KEY_PASSWORD") ?: ""
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        compose = true
    }
    composeOptions {
        kotlinCompilerExtensionVersion = "1.5.11"
    }
    sourceSets {
        getByName("main") {
            java.srcDirs("src/main/kotlin")
            jniLibs.srcDirs(
                "src/main/jniLibs",
                layout.buildDirectory.dir("generated/jniLibs").get().asFile.absolutePath
            )
        }
    }
    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
        jniLibs {
            pickFirsts.add("**/libc++_shared.so")
            keepDebugSymbols += "**/*.so"
        }
    }
}

dependencies {
    // Termux terminal emulator
    implementation(project(":terminal-view"))

    implementation("androidx.compose.ui:ui-util")
    implementation("androidx.core:core-ktx:1.12.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.7.0")
    implementation("androidx.lifecycle:lifecycle-service:2.7.0")
    implementation("androidx.activity:activity-compose:1.8.2")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation(platform("androidx.compose:compose-bom:2024.02.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    // Portal's Rust engine display host: GameActivity owns the Surface and
    // loads liblocaldesktop.so via android.app.lib_name.
    implementation("androidx.games:games-activity:4.4.0")

    // OkHttp for downloading
    implementation("com.squareup.okhttp3:okhttp:4.12.0")

    // Pure-Java tar/xz/zstd extraction for rootless (proot) mode — no busybox needed
    implementation("org.apache.commons:commons-compress:1.26.2")
    implementation("org.tukaani:xz:1.9")
    // commons-compress' ZstdCompressorInputStream needs the zstd-jni runtime
    implementation("com.github.luben:zstd-jni:1.5.7-26")

    // Coroutines
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.7.3")

    // CameraX
    val cameraxVersion = "1.3.1"
    implementation("androidx.camera:camera-core:$cameraxVersion")
    implementation("androidx.camera:camera-camera2:$cameraxVersion")
    implementation("androidx.camera:camera-lifecycle:$cameraxVersion")

    // UniFFI and JNA dependencies
    implementation("net.java.dev.jna:jna:5.13.0@aar")
    implementation("com.github.topjohnwu.libsu:core:5.2.2")

    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.5")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.1")
    androidTestImplementation(platform("androidx.compose:compose-bom:2024.02.00"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-tooling")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}

// ---------------------------------------------------------------------------
// Winland desktop Rust engine.
//
// The engine source lives in ../engine and is compiled by us; the repository
// never ships a prebuilt libwinland_desktop.so. Gradle runs cargo before the
// native libraries are merged so the APK always contains the locally built
// library. Set WINLAND_CARGO_JOBS to limit parallelism on low-memory devices.
// ---------------------------------------------------------------------------
val rustJniOut = layout.buildDirectory.dir("generated/jniLibs/arm64-v8a")

val cargoBuildEngine by tasks.registering(Exec::class) {
    group = "build"
    description = "Builds libwinland_desktop.so from the vendored Rust engine"
    val outDir = rustJniOut.get().asFile
    inputs.dir(rootProject.file("engine/src"))
    inputs.file(rootProject.file("engine/Cargo.toml"))
    inputs.file(rootProject.file("engine/Cargo.lock"))
    inputs.file(rootProject.file("engine/build.rs"))
    outputs.dir(outDir)
    commandLine(
        "bash",
        rootProject.file("scripts/build-engine.sh").absolutePath,
        outDir.absolutePath
    )
}

tasks.named("preBuild").configure { dependsOn(cargoBuildEngine) }
