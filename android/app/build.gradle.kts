import com.android.build.api.variant.FilterConfiguration
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
    alias(libs.plugins.ktlint)
}

// The version of the APK: the release tag in CI (-PmoreaderVersion=0.1.5, a leading "v" is fine), else the version of
// the server workspace, so a local build has a sensible one. Tags must be vX.Y.Z or, for a test build, vX.Y.Z-rc.N.
val moreaderVersion: String =
    (
        providers.gradleProperty("moreaderVersion").orNull?.takeIf { it.isNotBlank() }
            ?: providers
                .fileContents(rootProject.layout.projectDirectory.file("../server/Cargo.toml"))
                .asText
                .get()
                .let { Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(it)?.groupValues?.get(1) }
            ?: error("no version in server/Cargo.toml")
    ).removePrefix("v")

// major*1_000_000 + minor*10_000 + patch*100; a release candidate sits just below its release (that - 100 + N). The same
// as SemanticVersion.versionCodeOf (app/moreader/update; SemanticVersionTest checks that they agree). With the ABI digit
// below (times 10) it stays under Android's 2_100_000_000.
val baseVersionCode: Int =
    run {
        val match =
            Regex("""(\d{1,3})\.(\d{1,2})\.(\d{1,2})(?:-rc\.?([1-9]\d?))?""").matchEntire(moreaderVersion)
                ?: error("moreaderVersion must be X.Y.Z or X.Y.Z-rc.N with minor, patch and N below 100, not $moreaderVersion")
        val (major, minor, patch) = match.groupValues.subList(1, 4).map { it.toInt() }
        val candidate = match.groupValues[4].toIntOrNull()
        require(major < 210) { "major version $major does not fit in a versionCode" }
        val release = major * 1_000_000 + minor * 10_000 + patch * 100
        (if (candidate == null) release else release - 100 + candidate).also { require(it > 0) { "$moreaderVersion has no versionCode" } }
    }
val abiCodes = mapOf("armeabi-v7a" to 1, "arm64-v8a" to 2)

/** A signing value from the environment or from a Gradle property; blank counts as not set. */
fun signingValue(name: String): String? =
    (System.getenv(name) ?: providers.gradleProperty(name).orNull)?.takeIf { it.isNotBlank() }

android {
    namespace = "app.moreader"
    // androidx releases since the autumn require compiling against API 37.1; targetSdk stays 36 (see README).
    compileSdk {
        version = release(37) {
            minorApiLevel = 1
        }
    }
    buildToolsVersion = "36.1.0"

    defaultConfig {
        applicationId = "app.moreader"
        buildConfigField("boolean", "UPDATES", "true")
        minSdk = 26
        targetSdk = 36
        versionCode = baseVersionCode
        versionName = moreaderVersion
    }

    // The release key is read from the environment or from Gradle properties (~/.gradle/gradle.properties), never from
    // the repo (android/README.md). Without a keystore the release build is unsigned and still succeeds.
    signingConfigs {
        if (signingValue("MOREADER_KEYSTORE") != null) {
            create("release") {
                storeFile = file(signingValue("MOREADER_KEYSTORE")!!.replaceFirst(Regex("^~"), System.getProperty("user.home")))
                storePassword = signingValue("MOREADER_KEYSTORE_PASSWORD")
                keyAlias = signingValue("MOREADER_KEY_ALIAS") ?: signingValue("MOREADER_KEYSTORE_ALIAS")
                keyPassword = signingValue("MOREADER_KEY_PASSWORD") ?: signingValue("MOREADER_KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            // R8 with the keep rules of proguard-rules.pro, and unused resources removed (ADR 0015).
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }

        // The test app beside the real one (android/README.md, "Measuring on a phone"): what is released, under another
        // name, with timing marks in the log (:marks). It has a key of this machine, so it can never replace the real app
        // or be taken for it, it offers no updates, and nothing builds it by itself: `assemblePerf`.
        create("perf") {
            initWith(getByName("release"))
            applicationIdSuffix = ".perf"
            signingConfig = signingConfigs.getByName("debug")
            buildConfigField("boolean", "UPDATES", "false")
        }
    }

    // One APK per ABI, phones only: no x86, no universal APK. (Debug builds are split the same way.)
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a")
            isUniversalApk = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        // Readium (the EPUB and PDF reader) requires it; its AAR metadata fails the build without.
        isCoreLibraryDesugaringEnabled = true
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    // The languages the app speaks. The libraries bring their few words ("Close sheet", "Play services is missing") in more
    // than eighty, which only make the resources larger, and a screen of two languages on a phone set to a third.
    androidResources {
        localeFilters += listOf("en", "pt", "pt-rBR")
    }

    // The app switches language itself (i18n/README.md): a bundle must not leave the other language out.
    bundle {
        language {
            enableSplit = false
        }
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
        // Every string ships in English and Portuguese (i18n/README.md).
        error += setOf("MissingTranslation", "ExtraTranslation")
        lintConfig = file("lint.xml")
        checkReleaseBuilds = true
        // targetSdk 36 is a deliberate choice (behaviour changes of 37 get tested first, see README).
        // Dependency updates are a deliberate, reviewed change (see gradle/libs.versions.toml).
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
    }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

// Every split has its own versionCode (10 * base + 2 for arm64, + 1 for armv7), so each can be updated on its own.
androidComponents {
    onVariants { variant ->
        variant.outputs.forEach { output ->
            val abi = output.filters.firstOrNull { it.filterType == FilterConfiguration.FilterType.ABI }?.identifier
            output.versionCode.set(baseVersionCode * 10 + (abiCodes[abi] ?: 0))
        }
    }
}

// The checks of a release build say nothing new about the test app, and take more memory than its build.
tasks.configureEach {
    if (name.startsWith("lintVital") && name.contains("Perf")) enabled = false
}

ksp {
    // Room's exported schemas are committed: they document every released database version.
    arg("room.schemaLocation", "$projectDir/schemas")
}

ktlint {
    version.set(libs.versions.ktlint.get())
    android.set(false)
}

tasks.withType<Test>().configureEach {
    maxHeapSize = "1g"
    maxParallelForks = 1
    // The API contract test reads the server's OpenAPI document: rerun when it changes.
    inputs.file(rootProject.file("../openapi.json")).withPropertyName("openapiJson")
    // Books from the phone are tested against files the server's scanner is tested against too (ADR 0024).
    inputs.dir(rootProject.file("../fixtures/phone")).withPropertyName("phoneFixtures")
    inputs.file(rootProject.file("../fixtures/author_sort.json")).withPropertyName("authorSortFixture")
    inputs.file(rootProject.file("../fixtures/in-step.json")).withPropertyName("inStepFixture")
    testLogging {
        events("failed")
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
}

dependencies {
    coreLibraryDesugaring(libs.desugar.jdk.libs)
    implementation(project(":feature:reader"))
    implementation(project(":marks"))
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.core.ktx)
    // MainActivity is a FragmentActivity: Readium's navigators are fragments.
    implementation(libs.androidx.fragment.compose)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    implementation(libs.androidx.compose.material3.adaptive)

    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.room.ktx)
    ksp(libs.androidx.room.compiler)
    implementation(libs.androidx.paging.runtime)
    implementation(libs.androidx.paging.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.session)
    implementation(libs.androidx.media3.inspector)
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(project(":feature:comic"))

    // On-device translation (ADR 0007), behind the Translator interface.
    implementation(libs.mlkit.translate)
    implementation(libs.play.services.base)
    implementation(libs.okhttp)
    // Books from the phone (ADR 0024).
    implementation(libs.commons.codec)
    implementation(libs.junrar)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)

    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)

    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.androidx.test.ext.junit)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.androidx.room.testing)
    testImplementation(libs.androidx.work.testing)
    testImplementation(libs.androidx.paging.testing)
}
