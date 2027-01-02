# R8 rules of the release build (ADR 0015). Most libraries ship their own consumer rules inside their AARs
# (Room, Media3, WorkManager, Coil, OkHttp, Readium's navigators); what is here is what the app itself needs, plus
# explicit copies of the rules that matter most, so a library that drops its rules does not break the release silently.

# Keep line numbers for crash reports; the mapping file of the build de-obfuscates them.
-keepattributes SourceFile,LineNumberTable,Signature,InnerClasses,EnclosingMethod,*Annotation*
-renamesourcefileattribute SourceFile

# ---- kotlinx.serialization: the wire types (data/api), the outbox payloads (data/sync), the download manifest ----
# The generated `$serializer` classes and `Companion.serializer()` are looked up by name at run time.
-keepclassmembers class app.moreader.** {
    *** Companion;
}
-keepclasseswithmembers class app.moreader.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class app.moreader.**$$serializer { *; }
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-dontnote kotlinx.serialization.AnnotationsKt

# ---- Room: the database class is created by name (`MoreaderDatabase_Impl`); entities and DAOs are generated code ----
-keep class * extends androidx.room.RoomDatabase
-keep @androidx.room.Entity class *
-dontwarn androidx.room.paging.**

# ---- WorkManager: workers are created by class name from the stored job (DownloadWorker, SyncWorker) ----
-keep class * extends androidx.work.ListenableWorker {
    public <init>(android.content.Context, androidx.work.WorkerParameters);
}

# ---- Media3: the session service is started by the system and by name ----
-keep class app.moreader.audio.PlaybackService { *; }
-dontwarn androidx.media3.**

# ---- Readium (EPUB, PDF) ----
# Navigators, publications and their parsers are loaded by reflection and service files; the PDF adapter calls into
# PdfiumAndroid through JNI, which looks Java classes and fields up by name.
-keep class org.readium.r2.** { *; }
-keep class org.readium.adapter.pdfium.** { *; }
-keep class com.shockwave.pdfium.** { *; }
-dontwarn org.readium.**

# ---- androidx.pdf (the new PDF view, ADR 0039) ----
# It ships no rules of its own (beta01). What crosses between the app and its isolated process is read by both with the
# same code (AIDL and Parcelables); the service is started by name.
-keep class androidx.pdf.PdfDocumentRemote** { *; }
-keep class androidx.pdf.service.** { *; }
-keep class androidx.pdf.models.** { *; }
-keep class androidx.pdf.content.** { *; }

# ---- WebView bridges (foliate-js reader, Readium's own) ----
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# ---- Coil 3 and OkHttp: network and image components are registered by name ----
-keep class coil3.** { *; }
-dontwarn coil3.**
-dontwarn okhttp3.internal.platform.**
-dontwarn org.conscrypt.**
-dontwarn org.bouncycastle.**
-dontwarn org.openjsse.**

# ---- JSoup (Readium) and Kotlin ----
-dontwarn org.jsoup.**
-dontwarn kotlin.reflect.jvm.internal.**
-dontwarn javax.annotation.**

# ---- ML Kit translation (ADR 0007) ----
# A model download failed in the release build only ("getClass() on a null object reference"): ML Kit
# bundles its own renamed copy of protobuf-lite (com.google.android.gms.internal.mlkit_*), which reads
# message fields by name, and finds its components and telemetry (datatransport) by name too. R8 must
# leave all of that as it is.
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_** { *; }
-keep class com.google.android.datatransport.** { *; }
-keep class com.google.firebase.components.** { *; }
-keep class com.google.firebase.encoders.** { *; }
-dontwarn com.google.mlkit.**
