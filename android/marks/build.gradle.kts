import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// Timing marks for the test app `app.moreader.perf` (android/README.md, "Measuring on a phone"). Only the build type `perf`
// has them: the other build types get inline functions with empty bodies (`src/unmarked`), so a call compiles to nothing.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.ktlint)
}

android {
    namespace = "app.moreader.marks"
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }
    buildToolsVersion = "36.1.0"

    defaultConfig {
        minSdk = 26
    }

    buildTypes {
        create("perf") { initWith(getByName("release")) }
    }

    // The marks are only in this one.
    testBuildType = "perf"

    sourceSets {
        for (type in listOf("debug", "release")) getByName(type).kotlin.directories.add("src/unmarked/kotlin")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

ktlint {
    version.set(libs.versions.ktlint.get())
    android.set(false)
}

dependencies {
    // What is marked: the app brings the libraries itself.
    compileOnly(libs.okhttp)
    compileOnly(libs.androidx.lifecycle.runtime.compose)
    "perfImplementation"(libs.kotlinx.coroutines.android)
    testImplementation(libs.junit)
    testImplementation(libs.okhttp)
    testImplementation(libs.androidx.lifecycle.runtime.compose)
}
