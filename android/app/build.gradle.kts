plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Release signing comes from the environment (CI takes it from repository secrets).
val keystore: String? = System.getenv("TOFU_KEYSTORE")?.takeIf { it.isNotBlank() }

android {
    namespace = "app.tofu"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.tofu"
        minSdk = 26
        targetSdk = 35
        versionCode = (findProperty("tofu.versionCode") as String?)?.toInt() ?: 1
        versionName = (findProperty("tofu.versionName") as String?) ?: "0.1.0"
    }

    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("TOFU_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("TOFU_KEY_ALIAS")
                keyPassword = System.getenv("TOFU_KEY_PASSWORD")?.takeIf { it.isNotBlank() }
                    ?: System.getenv("TOFU_KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without a key (local builds) the debug key keeps the APK installable.
            signingConfig = signingConfigs.getByName(if (keystore != null) "release" else "debug")
        }
    }

    // One universal APK; compressed libraries keep the download small.
    packaging {
        jniLibs { useLegacyPackaging = true }
        // Kotlin reflection metadata is not used.
        resources { excludes += listOf("kotlin/**", "kotlin-tooling-metadata.json", "DebugProbesKt.bin") }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    lint { abortOnError = true; checkReleaseBuilds = true }
}
