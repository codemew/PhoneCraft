# LightCraft on Android

`apps/lightcraft-android` runs the same engine and egui interface as the desktop app on an Android phone or
tablet, in a `NativeActivity` drawn with Vulkan. There is no Java or Kotlin code. It is laid out for foldables: the
layout follows the screen as it is folded, unfolded, turned or resized, without starting again.

## Build and install

One-time setup, on any computer:

1. Install the Rust target: `rustup target add aarch64-linux-android`.
2. Install Android Studio, or only its [command-line tools](https://developer.android.com/studio#command-line-tools-only),
   and a Java runtime (17 or later). Then:

   ```sh
   sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358"
   ```

3. Set `ANDROID_HOME` to the SDK's folder, unless it is in the place Android Studio puts it.

```sh
cargo xtask android             # → <target>/android/lightcraft.apk
cargo xtask android --install   # build, then install and start it on the phone connected over USB
cargo xtask android --dev       # unoptimized (faster to compile, slow to run)
cargo xtask android --dist      # slower to compile: thin LTO, as a release is built
cargo xtask android --emulator  # for an x86_64 emulator instead of a phone
```

`--install` needs USB debugging: on the phone, tap Settings ▸ About phone ▸ Software information ▸ Build number seven
times, then turn on Settings ▸ Developer options ▸ USB debugging. Without a cable, copy `lightcraft.apk` to the phone,
tap it in the phone's file manager and allow that app to install unknown apps.

**The signing key.** Android installs an update only over an app signed with the same key. The first build makes a key
for this computer, `~/.android/lightcraft-local.keystore`. To build on several computers, copy that file, or set
`LIGHTCRAFT_ANDROID_KEYSTORE`, `LIGHTCRAFT_ANDROID_KEYSTORE_PASSWORD` and (unless it is `lightcraft`)
`LIGHTCRAFT_ANDROID_KEY_ALIAS`. With another key, remove the app first: the library stays (see below), the app's
settings and downloaded models go. Never commit a key.

HEIC photos, which Samsung's camera can save, need `--features heif`. It is off by default because HEVC is patented.
Chinese and Japanese text needs the fonts of `storytold/craft-fonts` at build time (`CRAFT_FONTS_DIR`), as on the
desktop.

## First start

LightCraft works on photo files where they are, and keeps its library in `Pictures/LightCraft Library` in the phone's
storage. Android allows that only with **All files access**: the first start shows a window whose **Open Settings**
button leads to that switch. Turn it on, come back, and the library opens. **Continue Without Saving** tries the app
without it.

The library outlives the app: remove and reinstall LightCraft, allow the access again, and it is all there. A
`.nomedia` file in it keeps its thumbnails out of the phone's Gallery.

## Fingers

`crates/ui-egui/src/touch.rs` turns fingers into what the interface understands:

| Finger | Does |
|---|---|
| Tap | Click |
| Double tap | Double click: opens a photo from the grid, resets a slider |
| Tap on the open photo | Zooms to that place, and back to the whole photo |
| Touch and hold | Right click, with a short buzz: the menu of the photo, album, slider or curve under the finger |
| Swipe up or down | Scrolls, wherever the finger lands; a slider under it doesn't move |
| Move sideways | Drags what is under the finger: a slider, a panel's edge |
| Swipe sideways on a whole photo | The next or previous photo |
| Pinch | Zooms the photo, or the grid's thumbnails |
| Drag on a zoomed photo, the map, a curve or a colour wheel | Moves it, in every direction |
| Drag with the brush, a mask or the crop tool | Works on the photo; two fingers still zoom it |
| Touch and hold, then move | Carries a photo, where the hold opens no menu |
| Back | Closes the menu, window or tool that is open, then goes to the grid, then leaves the app |

How long a hold takes is the phone's own setting (Accessibility ▸ Touch and hold delay). A photo's menu has **Select
Several**: then each tap adds a photo to the selection, until **Stop Selecting** or Back.

A mouse, trackpad and keyboard connected to the phone work as on the desktop.

## Screens

| Screen | Layout |
|---|---|
| Unfolded, or a tablet | The photo and the panels side by side, as in a small desktop window |
| Folded, or any window too narrow for that | The photo above, the open panels as tabs below. The line between them can be dragged; closing the panel (its icon in the strip) gives the photo the whole height. The filmstrip is hidden while a panel is open |

The interface keeps clear of the status bar, the navigation bar, the camera hole and the on-screen keyboard. Settings ▸
Interface scales it. To look at a screen without a phone, `lightcraft-cli snapshot --touch` renders one:

```sh
lightcraft-cli snapshot --demo --touch --size 932x704 --scale 2.625 -o unfolded.png
lightcraft-cli snapshot --demo --touch --size 416x657 --scale 3 -o folded.png
```

## What is different from the desktop

- Files and folders are chosen in LightCraft's own window (`crates/ui-egui/src/file_browser.rs`): Android's chooser
  answers with a document, not with a path the engine can open. A card or drive on the USB port is listed there when
  Android gives apps a folder for it.
- Edits are written to the library's log as they are made, and settings every second: Android can end an app in the
  background without telling it.
- An export or a merge runs while the app is on screen, and keeps the screen on. In the background Android may
  pause it, or end the app with it.
- The second window opens as a floating panel inside the app.
- Not there: drag and drop from other apps, editing in an external app, adding exports to Apple
  Photos, camera tethering, display profiles, choosing face models or saving slideshow and print templates to a file,
  the control server (`--control`), and automatic updates (install a newer APK over the old one).

## How it fits together

- `src/app.rs`: the host. Opens the window, the library and the settings; the safe area; Back; saving.
- `src/java.rs`: the few calls Android offers only to Java, through JNI (the permission page, links, the buzz). With
  the entry point in `src/lib.rs`, the only `unsafe` code of the app.
- `src/screen.rs`, `src/prefs.rs`: the safe area's edges and the settings file, tested on any computer.
- `AndroidManifest.xml`, `res/`: linked by `cargo xtask android` (`xtask/src/android.rs`) with the SDK's `aapt2`,
  `zipalign` and `apksigner`. The app targets Android 14 (API 34): from API 35 on Android draws apps under its bars, and
  from 36 on Back no longer arrives as a key, which `NativeActivity` needs Java code for. The library is stored on
  16 KB pages, which newer phones need.
- The log: `adb logcat -s RustStdoutStderr`.
