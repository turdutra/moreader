import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// The ebook reader (ADR 0013): EPUB and PDF through Readium, MOBI/AZW3/FB2 through foliate-js in a
// locked-down WebView. It knows nothing about the server, networking or auth: the app downloads the
// book with its own OkHttpClient and hands over a local file, plus the saved position.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ktlint)
}

android {
    namespace = "app.moreader.feature.reader"
    // androidx releases since the autumn require compiling against API 37.1 (the app does the same).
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
        // For the test app (android/README.md, "Measuring on a phone"): the release build with timing marks.
        create("perf") { initWith(getByName("release")) }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    lint {
        abortOnError = true
        warningsAsErrors = false
        // Every string ships in English and Portuguese (i18n/README.md).
        error += setOf("MissingTranslation", "ExtraTranslation")
        // Dependency updates are a deliberate, reviewed change (see gradle/libs.versions.toml).
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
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

// foliate-js lives once in the repository, in web/src/vendor/foliate-js (pinned, MIT, ADR 0010). The
// WebView reader needs the same files, so they are copied into the APK's assets at build time instead
// of being committed a second time. Only the modules the reader imports are copied (no PDF, comic).
abstract class CopyFoliateTask : DefaultTask() {
    @get:InputDirectory
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val foliateDir: DirectoryProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun copy() {
        val out = outputDir.get().asFile.resolve("foliate")
        out.deleteRecursively()
        val files =
            listOf(
                "view.js",
                "epub.js",
                "epubcfi.js",
                "paginator.js",
                "fixed-layout.js",
                "overlayer.js",
                "progress.js",
                "text-walker.js",
                "mobi.js",
                "fb2.js",
                "search.js",
                "tts.js",
                "vendor/zip.js",
                "vendor/fflate.js",
                "LICENSE",
                "COMMIT",
            )
        files.forEach { name ->
            val source = foliateDir.get().asFile.resolve(name)
            check(source.isFile) { "foliate-js file missing: $source (is web/src/vendor/foliate-js complete?)" }
            val target = out.resolve(name)
            target.parentFile.mkdirs()
            source.copyTo(target)
        }
    }
}

val copyFoliate =
    tasks.register<CopyFoliateTask>("copyFoliate") {
        foliateDir.set(rootProject.layout.projectDirectory.dir("../web/src/vendor/foliate-js"))
        outputDir.set(layout.buildDirectory.dir("generated/foliateAssets"))
    }

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(copyFoliate, CopyFoliateTask::outputDir)
    }
}

ktlint {
    version.set(libs.versions.ktlint.get())
    android.set(false)
}

tasks.withType<Test>().configureEach {
    maxHeapSize = "1g"
    maxParallelForks = 1
    // Tests read the web client's locator code and the brand tokens, to catch drift between the clients.
    inputs.dir(rootProject.layout.projectDirectory.dir("../web/src/lib/reader")).withPropertyName("webReader")
    inputs.file(rootProject.layout.projectDirectory.file("../docs/brand/tokens.json")).withPropertyName("brandTokens")
    testLogging {
        events("failed")
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
}

dependencies {
    implementation(project(":marks"))
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.fragment.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.webkit)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.jsoup)

    implementation(libs.readium.shared)
    implementation(libs.readium.streamer)
    implementation(libs.readium.navigator)
    implementation(libs.readium.adapter.pdfium.document)
    implementation(libs.readium.adapter.pdfium.navigator)
    compileOnly(libs.pdf.viewer)
    // The new PDF view (ADR 0039, 9): the view, and the isolated service that parses the file.
    implementation(libs.androidx.pdf.core)
    implementation(libs.androidx.pdf.viewer)
    implementation(libs.androidx.pdf.document.service)
    implementation(libs.google.material)
    // Read aloud (ADR 0020): Readium's TTS navigator on the Android voices.
    api(libs.readium.navigator.media.tts)
    // The player a speech engine presents to the media session.
    api(libs.androidx.media3.common)

    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.androidx.test.ext.junit)
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.kotlinx.coroutines.test)
    // Runs the small script that turns pages.
    testImplementation(libs.rhino)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
