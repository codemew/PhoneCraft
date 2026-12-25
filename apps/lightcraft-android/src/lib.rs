//! PhoneCraft on Android: the same egui UI as the desktop app, in a `NativeActivity`.
//!
//! Build with `cargo xtask android` (→ `target/android/phonecraft.apk`); see `docs/android.md`.
//! Differences from the desktop host:
//! - fingers instead of a mouse: [`lightcraft_ui_egui::touch`] turns taps, touch and hold, swipes and
//!   pinches into what the interface understands, and the Back gesture closes what is open;
//! - the interface keeps clear of the status bar, the navigation bar, the camera cutout and the
//!   keyboard ([`screen`]), and follows the phone as it is folded, unfolded and turned;
//! - Android has no file dialogs that answer with a path: PhoneCraft's own file browser
//!   ([`lightcraft_ui_egui::file_browser`]) picks files and folders. Reading them needs the "All files
//!   access" permission, which the first launch asks for;
//! - the system ends a background app without a word, so settings are saved every second ([`prefs`];
//!   edits are in the library's log as they are made).
//!
//! `unsafe` is allowed only in [`java`] and for the entry point's symbol name.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod prefs;
pub mod screen;

#[cfg(target_os = "android")]
mod app;
#[cfg(target_os = "android")]
mod early;
#[cfg(target_os = "android")]
mod java;
#[cfg(target_os = "android")]
mod logcat;

/// Where Android starts the app: `NativeActivity` loads this library and calls this on a thread of
/// its own.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
// SAFETY: android-activity declares this symbol with exactly this signature, and no other item in
// the library exports the name.
#[unsafe(no_mangle)]
fn android_main(android: winit::platform::android::activity::AndroidApp) {
    app::run(android);
}
