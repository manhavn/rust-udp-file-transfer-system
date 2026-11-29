# Android client (Kotlin / Jetpack Compose)

This directory contains the Android app for the Rust UDP File Transfer System. It uses Jetpack Compose Material 3 for its UI and the Rust native library (`client_lib`) via FFI/JNA for file transfers.

## Build an APK

From the project root, run one of the provided scripts:

```bash
./build_debug.sh    # debug build
./build_release.sh  # signed release build
```

These scripts build native `libclient_lib.so` libraries for Android ABIs such as `arm64-v8a`, `armeabi-v7a`, `x86_64`, and `x86`, copy them into `app/src/main/jniLibs/`, and run Gradle to produce an APK under `app/build/outputs/apk/`. You need the Android SDK/NDK and configured Rust Android targets; see the build scripts for environment requirements.

## App localization (EN / VI)

The app defaults to **English (EN)** on a new installation, regardless of the device system language. Tap **EN** or **VI** at the top of either app tab to switch immediately. The selection is saved in Android SharedPreferences (`udp_transfer_prefs`, key `app_language`).

Source files:

- `app/src/main/java/com/filetransfersystem/AppI18n.kt` — app-specific locale resource lookup and shared translation access.
- `app/src/main/res/values/strings.xml` — English/default resources.
- `app/src/main/res/values-vi/strings.xml` — Vietnamese resources.
- `app/src/main/java/com/filetransfersystem/MainActivity.kt` — EN / VI control and translated Compose UI.
- `app/src/main/java/com/filetransfersystem/UploadForegroundService.kt` — notification and transfer-status translations.

Language changes do not stop an active upload. New history records store an error/result code so their status can be displayed in the current language; legacy free-form history errors can remain in their original language.

## Main components

- `MainActivity.kt` — file selection, network settings, progress, history, and language toggle.
- `AppI18n.kt` — language preference, locale lookup, and error code resource mappings.
- `RustUploaderLib.kt` — Rust native uploader bindings and progress callback plumbing.
- `UploadForegroundService.kt` — foreground `dataSync` upload independent of the Activity lifecycle.
- `UploadServiceState.kt` — persist/recover the last background transfer state.
- `UploadWorker.kt` — previous WorkManager-based integration (not the primary user-triggered upload path).

## Permissions and background uploads

The app uses the Storage Access Framework (`OpenDocument`) to select files without unrestricted storage access. Files are copied to a private persistent directory before being sent by the foreground service.

Required permissions:

```xml
<uses-permission android:name="android.permission.INTERNET" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" />
```

`POST_NOTIFICATIONS` is declared for optional notification display on supported Android versions, but **Android 13+ does not require that runtime permission to start a foreground service**. The service still supplies the mandatory notification to Android and can continue uploading with notification permission denied. Battery-saving policies on some phones can still affect background work. See [BACKGROUND_UPLOAD.md](BACKGROUND_UPLOAD.md).

## Example: invoke the Rust uploader

```kotlin
val result = RustUploader.performUpload(
    filePath = "/path/to/test.mp4",
    serverIp = "192.168.1.100",
    udpPort = 5000,
    httpPort = 8080,
    blockSize = 16384,
    password = null,
    onProgress = { progress ->
        println("${progress.percent}% - ${progress.bytesPerSecond} B/s")
    }
)
if (result == 0) {
    // Transfer completed successfully.
}
```

The app's normal upload flow calls `UploadForegroundService.start(...)`, which owns the Rust work and sends progress updates to Compose through `UploadServiceState`. See [PROGRESS.md](PROGRESS.md) for ACK-based progress and ETA details.
