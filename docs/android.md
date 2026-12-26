# PhoneCraft on Android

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
cargo xtask android             # → <target>/android/phonecraft.apk
cargo xtask android --install   # build, then install and start it on the phone connected over USB
cargo xtask android --dev       # unoptimized (faster to compile, slow to run)
cargo xtask android --dist      # slower to compile, for a smaller and slightly faster app (thin LTO)
cargo xtask android --emulator  # for an x86_64 emulator instead of a phone
```

`--install` needs USB debugging: on the phone, tap Settings ▸ About phone ▸ Software information ▸ Build number seven
times, then turn on Settings ▸ Developer options ▸ USB debugging. Without a cable, copy `phonecraft.apk` to the phone,
tap it in the phone's file manager and allow that app to install unknown apps.

**The signing key.** Android installs an update only over an app signed with the same key. The first build makes a key
for this computer, `~/.android/lightcraft-local.keystore`. To build on several computers, copy that file, or set
`LIGHTCRAFT_ANDROID_KEYSTORE`, `LIGHTCRAFT_ANDROID_KEYSTORE_PASSWORD` and (unless it is `lightcraft`)
`LIGHTCRAFT_ANDROID_KEY_ALIAS`. With another key, remove the app first: the library stays (see below), the app's
settings and downloaded models go. Never commit a key.

HEIC photos, which Samsung's camera can save, need `--features heif`. It is off by default because HEVC is patented; a
release has it, as the desktop packages do.
Chinese and Japanese text needs the fonts of `storytold/craft-fonts` at build time (`CRAFT_FONTS_DIR`), as on the
desktop.

## Releases

[`android-release.yml`](../.github/workflows/android-release.yml) builds the app on GitHub and drafts a GitHub Release
**PhoneCraft for Android v&lt;version&gt;** with `phonecraft-<version>-android-arm64.apk` and its checksum.

Once, give it a signing key. Every later release must be signed with the same one, so keep a copy of the file and its
password somewhere safe:

```sh
keytool -genkeypair -keystore lightcraft-release.keystore -alias lightcraft -keyalg RSA -keysize 4096 \
  -validity 10000 -dname "CN=PhoneCraft"
base64 < lightcraft-release.keystore   # the value of ANDROID_KEYSTORE
```

Then add two repository secrets on GitHub (Settings ▸ Secrets and variables ▸ Actions): `ANDROID_KEYSTORE`, the text the
last command prints, and `ANDROID_KEYSTORE_PASSWORD`. To let releases update an app you installed with `cargo xtask
android --install`, use that key instead: `~/.android/lightcraft-local.keystore` (its password is `android`).

To release:

1. Raise the version (`cargo xtask version set 0.24.1`) and push it, or give the version when starting the workflow.
2. Start **Android release** in the repository's Actions tab (this needs the workflow on the default branch), or push a
   tag: `git tag android-v0.24.1 && git push origin android-v0.24.1`. A version with a hyphen (`0.25.0-rc.1`) is a
   prerelease.
3. Check the draft in Releases, then publish it. A draft is visible only to people who can write to the repository. In a
   repository that also releases the desktop app, untick **Set as the latest release**: the AppImage updater follows
   the latest one.

To skip the draft, tick **publish** when starting the workflow: the release is public as soon as the app is built and
signed. Use it for a version you have already tried on a phone, because a published version can't be built again and
phones may have installed it by the time you find a fault. A pushed tag always makes a draft.

A run replaces the draft of the same version, and refuses a version that is published. **dry-run** builds without a key
and releases nothing; so does a pull request that changes the packaging. The unsigned app is then in the run's
artifacts. The key is given only to the job that signs, not to the one that compiles the dependencies.

The app must not carry the ArtCraft name or logos: [Taking LightCraft's updates](upstream.md#the-originals-brand).

## First start

PhoneCraft works on photo files where they are, and keeps its library in `Pictures/PhoneCraft Library` in the phone's
storage. Android allows that only with **All files access**: the first start shows a window whose **Open Settings**
button leads to that switch. Turn it on, come back, and the library opens. **Continue Without Saving** tries the app
without it.

Android then asks once whether PhoneCraft may use photos and videos. That is for the places they were taken at: without
**Allow all**, Android hides the GPS position in every photo it hands over, and the copies in the library lack it.

A library that an earlier test version made in `Pictures/LightCraft Library` stays there and opens as before.

The library outlives the app: remove and reinstall PhoneCraft, allow the access again, and it is all there. A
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
| Pinch | Zooms the photo, the map, or the grid's thumbnails |
| Drag on a zoomed photo, the map, a curve or a colour wheel | Moves it, in every direction |
| Drag with the brush, a mask or the crop tool | Works on the photo; two fingers still zoom it |
| Touch and hold, then move | Carries a photo, where the hold opens no menu |
| Back | Closes the menu, window or tool that is open, then goes to the grid, then leaves the app |

How long a hold takes is the phone's own setting (Accessibility ▸ Touch and hold delay). A photo's menu has **Select
Several**: then each tap adds a photo to the selection, until **Stop Selecting** or Back.

A mouse, trackpad and keyboard connected to the phone work as on the desktop.

## Screens

The layout follows the shape of the screen or window, not a list of devices:

| Screen | Layout |
|---|---|
| Wide enough (an unfolded phone, a tablet held sideways, a 4:3 tablet) | The photo and the panels side by side, as in a small desktop window |
| Small and wide (a phone held sideways) | The photo, and beside it the open panels as tabs of one column. The histogram scrolls with the sliders, which would have no room under it |
| Upright (a phone or a folded one, a tablet from 3:2 to 18:9) | The photo above, the open panels as tabs below. The filmstrip is hidden where it would leave the photo little room |

The line between the photo and the panels can be dragged. Closing the panel (its icon in the strip) gives the photo all
the room. The on-screen keyboard doesn't change the arrangement.

`every_screen_shows_the_photo_and_the_open_panels` in `crates/ui-egui/src/touch/tests.rs` checks 14 screens from 360
points wide, 21:9 to nearly square, each both ways up. Add a new shape to its list.

The interface keeps clear of the status bar, the navigation bar, the camera hole and the on-screen keyboard. The phone's
own Settings ▸ Display ▸ Screen zoom scales it. To look at a screen without a phone, `lightcraft-cli snapshot --touch`
renders one:

```sh
lightcraft-cli snapshot --demo --touch --size 932x704 --scale 2.625 -o unfolded.png
lightcraft-cli snapshot --demo --touch --size 416x657 --scale 3 -o folded.png
lightcraft-cli snapshot --demo --touch --size 800x1280 --scale 2 -o tablet.png
```

## What is different from the desktop

- Files and folders are chosen in PhoneCraft's own window (`crates/ui-egui/src/file_browser.rs`): Android's chooser
  answers with a document, not with a path the engine can open. A card or drive on the USB port is listed there when
  Android gives apps a folder for it.
- Edits are written to the library's log as they are made, and settings every second: Android can end an app in the
  background without telling it.
- An export or a merge runs while the app is on screen, and keeps the screen on. In the background Android may
  pause it, or end the app with it.
- A photo over 16.7 megapixels is exported in parts, prepared on the processor, so it takes longer than a smaller one
  (`docs/gpu-pipeline.md`, Limits). If an export ever looks wrong while the app shows the photo right, turn off Settings ▸
  Performance ▸ **Use the GPU for rendering**, export again, and report it with the phone's model.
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
