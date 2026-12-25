//! What Android offers only to Java, called through JNI. Every call answers `None` (and says why in
//! the log) instead of failing: none of them may take the app down.
#![allow(unsafe_code)]

use jni::objects::{JObject, JString, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};
use winit::platform::android::activity::AndroidApp;

type Result<T> = jni::errors::Result<T>;

/// A place photos can be on: the phone's own storage, a card reader or drive on the USB port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Its name, in the phone's language.
    pub name: String,
    pub path: String,
    /// The phone's own storage.
    pub primary: bool,
}

/// Let the calls below find the Java machine. First thing in the app.
pub fn init(android: &AndroidApp) {
    let vm = android.vm_as_ptr();
    if !vm.is_null() {
        // SAFETY: `vm_as_ptr` is the process's one JavaVM, which Android handed the activity and which outlives it.
        // It was checked not to be null, and Android's supports JNI 1.6.
        let _ = unsafe { JavaVM::from_raw(vm.cast()) };
    }
}

fn call<T>(what: &str, f: impl FnOnce(&mut Env<'_>) -> Result<T>) -> Option<T> {
    let vm = JavaVM::singleton().inspect_err(|e| log::warn!("{what}: {e}")).ok()?;
    let answer = vm.attach_current_thread(|env| {
        let answer = f(env);
        if env.exception_check() {
            // (left pending, it would make every later call on this thread fail)
            env.exception_describe();
            env.exception_clear();
        }
        answer
    });
    answer.inspect_err(|e| log::warn!("{what}: {e}")).ok()
}

fn with_activity<T>(android: &AndroidApp, what: &str, f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<T>) -> Option<T> {
    let raw = android.activity_as_ptr() as jni::sys::jobject;
    if raw.is_null() {
        return None;
    }
    call(what, |env| {
        // SAFETY: `activity_as_ptr` is a JNI global reference to the activity, which android-activity
        // keeps for as long as `android` lives, and `android` is borrowed for this whole call. It is
        // only borrowed here, never deleted, as its documentation asks.
        let activity = unsafe { env.as_cast_raw::<Global<JObject<'static>>>(&raw)? };
        f(env, activity.as_ref())
    })
}

fn text(env: &mut Env<'_>, object: JObject<'_>) -> Result<String> {
    if object.is_null() {
        return Err(jni::errors::Error::NullPtr("a text"));
    }
    let string = env.cast_local::<JString<'_>>(object)?;
    string.try_to_string(env)
}

fn path_of(env: &mut Env<'_>, file: &JObject<'_>) -> Result<String> {
    let path = env.call_method(file, jni_str!("getAbsolutePath"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    text(env, path)
}

/// Set an environment variable, through Android's own call for it. Call it before the app starts
/// threads of its own.
pub fn set_env(name: &str, value: &str) {
    call("setenv", |env| {
        let (name, value) = (env.new_string(name)?, env.new_string(value)?);
        env.call_static_method(
            jni_str!("android/system/Os"),
            jni_str!("setenv"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Z)V"),
            &[JValue::Object(&name), JValue::Object(&value), JValue::Bool(true)],
        )?
        .v()
    });
}

/// The top folder of the phone's shared storage (`/storage/emulated/0`), which holds `DCIM`, `Pictures`, `Download`.
pub fn shared_storage() -> Option<String> {
    call("getExternalStorageDirectory", |env| {
        let file = env
            .call_static_method(jni_str!("android/os/Environment"), jni_str!("getExternalStorageDirectory"), jni_sig!("()Ljava/io/File;"), &[])?
            .l()?;
        path_of(env, &file)
    })
}

/// Whether the user allowed LightCraft to read and write the files in shared storage.
pub fn may_use_files() -> bool {
    call("isExternalStorageManager", |env| {
        env.call_static_method(jni_str!("android/os/Environment"), jni_str!("isExternalStorageManager"), jni_sig!("()Z"), &[])?.z()
    })
    .unwrap_or(false)
}

fn show(env: &mut Env<'_>, activity: &JObject<'_>, action: &str, uri: Option<&str>) -> Result<()> {
    let action = env.new_string(action)?;
    let intent = match uri {
        Some(uri) => {
            let uri = env.new_string(uri)?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::Object(&uri)],
                )?
                .l()?;
            env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?
        }
        None => env.new_object(jni_str!("android/content/Intent"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&action)])?,
    };
    env.call_method(activity, jni_str!("startActivity"), jni_sig!("(Landroid/content/Intent;)V"), &[JValue::Object(&intent)])?.v()
}

/// Open the system page where the user allows LightCraft to use the files in shared storage.
pub fn ask_for_files(android: &AndroidApp) {
    let own_page = with_activity(android, "All files access", |env, activity| {
        let package = env.call_method(activity, jni_str!("getPackageName"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        let package = text(env, package)?;
        show(env, activity, "android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION", Some(&format!("package:{package}")))
    });
    if own_page.is_none() {
        // (a phone without a page per app has the list of all of them)
        with_activity(android, "All files access list", |env, activity| {
            show(env, activity, "android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION", None)
        });
    }
}

/// Ask for the places photos were taken at. Without it Android blanks the GPS position in every
/// photo it lets an app read, and a photo copied into the library would lose it for good.
pub fn ask_for_photo_places(android: &AndroidApp) {
    const PERMISSION: &str = "android.permission.ACCESS_MEDIA_LOCATION";
    with_activity(android, "photo locations", |env, activity| {
        let permission = env.new_string(PERMISSION)?;
        let granted =
            env.call_method(activity, jni_str!("checkSelfPermission"), jni_sig!("(Ljava/lang/String;)I"), &[JValue::Object(&permission)])?.i()?;
        if granted == 0 {
            return Ok(());
        }
        let list = env.new_object_array(1, jni_str!("java/lang/String"), &permission)?;
        env.call_method(
            activity,
            jni_str!("requestPermissions"),
            jni_sig!("([Ljava/lang/String;I)V"),
            &[JValue::Object(list.as_ref()), JValue::Int(1)],
        )?
        .v()
    });
}

/// The storage that can be read now: the phone's own, and what is plugged into it.
pub fn volumes(android: &AndroidApp) -> Vec<Volume> {
    with_activity(android, "storage volumes", |env, activity| {
        let service = env.new_string("storage")?;
        let manager = env
            .call_method(activity, jni_str!("getSystemService"), jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"), &[JValue::Object(&service)])?
            .l()?;
        let list = env.call_method(&manager, jni_str!("getStorageVolumes"), jni_sig!("()Ljava/util/List;"), &[])?.l()?;
        let count = env.call_method(&list, jni_str!("size"), jni_sig!("()I"), &[])?.i()?;
        let mut volumes = Vec::new();
        for i in 0..count.clamp(0, 32) {
            let volume = env.call_method(&list, jni_str!("get"), jni_sig!("(I)Ljava/lang/Object;"), &[JValue::Int(i)])?.l()?;
            let folder = env.call_method(&volume, jni_str!("getDirectory"), jni_sig!("()Ljava/io/File;"), &[])?.l()?;
            if folder.is_null() {
                continue; // not mounted
            }
            let name = env
                .call_method(
                    &volume,
                    jni_str!("getDescription"),
                    jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"),
                    &[JValue::Object(activity)],
                )?
                .l()?;
            volumes.push(Volume {
                name: text(env, name)?,
                path: path_of(env, &folder)?,
                primary: env.call_method(&volume, jni_str!("isPrimary"), jni_sig!("()Z"), &[])?.z()?,
            });
        }
        Ok(volumes)
    })
    .unwrap_or_default()
}

/// Open a web page in the browser.
pub fn open_url(android: &AndroidApp, url: &str) -> std::result::Result<(), String> {
    with_activity(android, "open a link", |env, activity| show(env, activity, "android.intent.action.VIEW", Some(url)))
        .ok_or_else(|| "no app on this phone opens it".to_string())
}

/// Leave the app the way Back does at its first page: it stays open behind the home screen.
pub fn leave(android: &AndroidApp) {
    with_activity(android, "leave the app", |env, activity| {
        env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[JValue::Bool(true)])?.z()
    });
}

/// How long touch and hold takes, in seconds: the user's own setting (Accessibility ▸ Touch and hold delay).
pub fn hold_seconds() -> Option<f64> {
    let ms = call("getLongPressTimeout", |env| {
        env.call_static_method(jni_str!("android/view/ViewConfiguration"), jni_str!("getLongPressTimeout"), jni_sig!("()I"), &[])?.i()
    })?;
    (100..=5000).contains(&ms).then(|| f64::from(ms) / 1000.0)
}

/// The short buzz of a touch and hold (silent when the user turned touch vibration off).
pub fn buzz(android: &AndroidApp) {
    let app = android.clone();
    // (views may be touched only on Java's main thread)
    android.run_on_java_main_thread(Box::new(move || {
        with_activity(&app, "vibrate", |env, activity| {
            let window = env.call_method(activity, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
            let view = env.call_method(&window, jni_str!("getDecorView"), jni_sig!("()Landroid/view/View;"), &[])?.l()?;
            const LONG_PRESS: i32 = 0;
            env.call_method(&view, jni_str!("performHapticFeedback"), jni_sig!("(I)Z"), &[JValue::Int(LONG_PRESS)])?.z()
        });
    }));
}

/// Whether Android has closed the app's activity.
pub fn is_closed(android: &AndroidApp) -> bool {
    with_activity(android, "isDestroyed", |env, activity| env.call_method(activity, jni_str!("isDestroyed"), jni_sig!("()Z"), &[])?.z())
        .unwrap_or(false)
}

/// Pixels per point of the screen the app is on now.
///
/// `AndroidApp::config` keeps saying what the screen was like when the app started: on a phone whose two screens
/// differ, folding it would leave everything drawn at the wrong size.
pub fn density(android: &AndroidApp) -> Option<f32> {
    with_activity(android, "screen density", |env, activity| {
        let resources = env.call_method(activity, jni_str!("getResources"), jni_sig!("()Landroid/content/res/Resources;"), &[])?.l()?;
        let metrics = env.call_method(&resources, jni_str!("getDisplayMetrics"), jni_sig!("()Landroid/util/DisplayMetrics;"), &[])?.l()?;
        env.get_field(&metrics, jni_str!("density"), jni_sig!("F"))?.f()
    })
    .filter(|density| density.is_finite() && *density > 0.0)
}

/// Keep the screen from going dark, or let it again.
///
/// Not with `AndroidApp::set_window_flags`: that waits until android-activity is done with the current event, and
/// the interface runs inside one, so the app would wait for itself.
pub fn keep_screen_on(android: &AndroidApp, on: bool) {
    let app = android.clone();
    android.run_on_java_main_thread(Box::new(move || {
        with_activity(&app, "keep the screen on", |env, activity| {
            const FLAG_KEEP_SCREEN_ON: i32 = 0x80;
            let window = env.call_method(activity, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
            let change = if on { jni_str!("addFlags") } else { jni_str!("clearFlags") };
            env.call_method(&window, change, jni_sig!("(I)V"), &[JValue::Int(FLAG_KEEP_SCREEN_ON)])?.v()
        });
    }));
}

/// End this process as Android itself ends an app it no longer needs.
pub fn end_process() {
    call("end the process", |env| {
        let pid = env.call_static_method(jni_str!("android/os/Process"), jni_str!("myPid"), jni_sig!("()I"), &[])?.i()?;
        env.call_static_method(jni_str!("android/os/Process"), jni_str!("killProcess"), jni_sig!("(I)V"), &[JValue::Int(pid)])?.v()
    });
}
