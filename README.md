<p align="center">
  <img src="assets/app-icon/hicolor/256x256/apps/ai.storyteller.lightcraft.png" width="128" height="128" alt="PhoneCraft icon: the letters PCr on a teal tile with a fold down its middle">
</p>

<h1 align="center">PhoneCraft</h1>

<h3 align="center">A photo library and raw developer for phones that fold.</h3>

<p align="center">
  <img src="docs/images/phonecraft-unfolded.jpg" alt="PhoneCraft on an unfolded phone: the photo in the middle, the library on the left and the Edit panel on the right" width="66%">
  <img src="docs/images/phonecraft-folded.jpg" alt="PhoneCraft on a folded phone: the photo above, the Edit panel below" width="26.5%">
</p>

PhoneCraft develops raw photos on an Android phone: exposure, colour, curves, masks, crop and lens corrections, albums,
keywords, search and export. Nothing is uploaded, and your original files are never changed.

- **Made for fingers.** Tap, swipe, pinch, and touch and hold for a photo's menu. Swiping over a slider scrolls; moving
  sideways on it changes it.
- **Follows the fold, and every screen.** Unfolded, the photo and the panels are side by side. Folded, the photo is above
  the tools. Fold or unfold at any time: the photo and the edit stay. Other phones and tablets work too, either way up.
- **Your files stay yours.** The library is a plain folder in the phone's storage and outlives the app.
- **Pure Rust**, drawn with Vulkan.

PhoneCraft is based on [LightCraft](https://github.com/storytold/lightcraft) by the ArtCraft team and takes its updates.
It is a project of its own, not made or endorsed by them.

## Install

You need a 64-bit ARM phone with Android 11 or later.

1. Download `phonecraft-<version>-android-arm64.apk` from [Releases](https://github.com/codemew/PhoneCraft/releases) on
   the phone and tap it. Allow your browser or file manager to install unknown apps if Android asks.
2. Open PhoneCraft and turn on **All files access** when it asks: it works on the photos where they are.

The library is in `Pictures/PhoneCraft Library`, exports go to `Pictures/PhoneCraft Exports`.

This is a young port, tested on an emulated foldable phone so far. Keep a copy of photos you can't replace.

## Build

With Rust, the Android SDK and its NDK installed ([details](docs/android.md)):

```sh
cargo xtask android --install   # build, install and start it on the phone connected over USB
```

The desktop app and the command line tool of LightCraft build from here too:

```sh
cargo run --release -p lightcraft
cargo run --release -p lightcraft-cli -- --help
```

## Read more

- [Android: building, releasing, gestures, limits](docs/android.md)
- [Taking LightCraft's updates](docs/upstream.md)
- [User guide](docs/user/index.md) and the other [documentation](docs/), written for LightCraft; most of it holds here
- [LightCraft's README](https://github.com/storytold/lightcraft#readme), for everything the engine can do
- [Rules for contributors and agents](AGENTS.md)

## License and credits

Copyright (c) 2026 ArtCraft Team, the LightCraft contributors and the PhoneCraft contributors.

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Required notices are in
[NOTICE](NOTICE), and the source and licence of every asset in [assets/ATTRIBUTION.md](assets/ATTRIBUTION.md).

PhoneCraft is not affiliated with Adobe. Adobe, Lightroom and Photoshop are trademarks of Adobe Inc.
