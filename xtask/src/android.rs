//! `cargo xtask android`: build `apps/lightcraft-android` and package it as an installable, signed APK in
//! `<target>/android/lightcraft.apk`, with the Android SDK's own command-line tools (no Gradle, no Java code).
//!
//! It needs the SDK's `build-tools`, a `platforms;android-*` and an NDK (`docs/android.md` says how to get them), and
//! the Rust target. The signing key is `LIGHTCRAFT_ANDROID_KEYSTORE`, or one made on first use in the user's home:
//! Android installs an update only over an app signed with the same key.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{cargo, metadata, root, run as step};

const PACKAGE: &str = "io.github.codemew.phonecraft";
const ACTIVITY: &str = "android.app.NativeActivity";
const LIBRARY: &str = "liblightcraft_android.so";
/// The oldest Android it runs on (11: "All files access" and the NDK calls the app links).
const MIN_SDK: u32 = 30;
/// The Android whose rules it follows. From 35 on, an app draws under the system's bars without being asked, and from
/// 36 on Back no longer arrives as a key.
const TARGET_SDK: u32 = 34;

/// A processor Android runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Abi {
    /// Its folder in the APK.
    name: &'static str,
    /// Rust's target, whose name is also the NDK compiler's prefix.
    triple: &'static str,
}

const PHONE: Abi = Abi { name: "arm64-v8a", triple: "aarch64-linux-android" };
const EMULATOR: Abi = Abi { name: "x86_64", triple: "x86_64-linux-android" };

#[derive(Debug, PartialEq, Eq)]
struct Options {
    abis: Vec<Abi>,
    profile: String,
    features: Option<String>,
    install: bool,
    /// Leave the signing to whoever has the key (`.github/workflows/android-release.yml`).
    unsigned: bool,
}

impl Options {
    fn parse(args: &[&str]) -> Result<Options, String> {
        let mut options = Options { abis: vec![PHONE], profile: "release".into(), features: None, install: false, unsigned: false };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match *arg {
                "--dev" => options.profile = "dev".into(),
                "--dist" => options.profile = "dist".into(),
                "--emulator" => options.abis = vec![EMULATOR],
                "--install" => options.install = true,
                "--unsigned" => options.unsigned = true,
                "--features" => options.features = Some(args.next().ok_or("--features needs a list")?.to_string()),
                other => {
                    return Err(format!("android: unknown option `{other}` (--dev, --dist, --emulator, --features LIST, --unsigned, --install)"));
                }
            }
        }
        if options.install && options.unsigned {
            return Err("android: a phone installs only a signed app: --install and --unsigned don't go together".into());
        }
        Ok(options)
    }
}

/// `a` before `b` as versions: "9.0.0" before "36.0.0".
fn version_key(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// Whether `name` is a released version ("36.0.0", "android-36.1"), not a preview ("android-37.2-beta3", "37.0.0-rc1") or
/// an extension of one ("android-36-ext19").
fn is_release(name: &str) -> bool {
    let version = name.strip_prefix("android-").unwrap_or(name);
    version.starts_with(|c: char| c.is_ascii_digit()) && version.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The newest released version among `dir`'s folders.
fn newest(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir());
    let versions = entries.map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).filter(|(name, _)| is_release(name));
    versions.max_by_key(|(name, _)| version_key(name)).map(|(_, path)| path)
}

/// The SDK's parts used here.
struct Sdk {
    root: PathBuf,
    build_tools: PathBuf,
    platform_jar: PathBuf,
    ndk_bin: PathBuf,
}

impl Sdk {
    fn find() -> Result<Sdk, String> {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_dir());
        let home = std::env::home_dir().unwrap_or_default();
        let root = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .iter()
            .find_map(|name| var(name))
            .or_else(|| {
                [
                    home.join("Android/Sdk"),
                    home.join("Library/Android/sdk"),
                    home.join("AppData/Local/Android/Sdk"),
                    PathBuf::from("/opt/android-sdk"),
                ]
                .into_iter()
                .find(|p| p.is_dir())
            })
            .ok_or("no Android SDK: set ANDROID_HOME to it (docs/android.md says how to install one)")?;
        let missing = |what: &str| format!("{} has no {what}: `sdkmanager \"{what}\"` installs it (docs/android.md)", root.display());
        let build_tools = newest(&root.join("build-tools")).ok_or_else(|| missing("build-tools;36.0.0"))?;
        let platform_jar =
            newest(&root.join("platforms")).map(|p| p.join("android.jar")).filter(|p| p.is_file()).ok_or_else(|| missing("platforms;android-36"))?;
        let ndk = var("ANDROID_NDK_HOME").or_else(|| newest(&root.join("ndk"))).ok_or_else(|| missing("ndk;28.2.13676358"))?;
        let host = if cfg!(target_os = "windows") {
            "windows-x86_64"
        } else if cfg!(target_os = "macos") {
            "darwin-x86_64"
        } else {
            "linux-x86_64"
        };
        let ndk_bin = ndk.join("toolchains/llvm/prebuilt").join(host).join("bin");
        if !ndk_bin.is_dir() {
            return Err(format!("{}: no compiler for this computer", ndk.display()));
        }
        Ok(Sdk { root, build_tools, platform_jar, ndk_bin })
    }

    fn tool(&self, name: &str) -> Command {
        let name = match name {
            "apksigner" if cfg!(windows) => "apksigner.bat".to_owned(),
            name => format!("{name}{}", std::env::consts::EXE_SUFFIX),
        };
        Command::new(self.build_tools.join(name))
    }

    fn compiler(&self, name: &str) -> PathBuf {
        self.ndk_bin.join(if cfg!(windows) { format!("{name}.cmd") } else { name.to_owned() })
    }
}

/// The version Android compares updates by. Android refuses an older one over a newer one.
fn version_code(version: &str) -> u32 {
    let mut parts = version.split(['.', '-', '+']).map(|n| n.parse::<u32>().unwrap_or(0));
    let mut next = |most: u32| parts.next().unwrap_or(0).min(most);
    next(2000) * 1_000_000 + next(999) * 1000 + next(999)
}

fn build(sdk: &Sdk, abi: Abi, options: &Options) -> Result<(), String> {
    let mut c = cargo();
    c.args(["build", "--locked", "--lib", "-p", "lightcraft-android", "--target", abi.triple, "--profile", &options.profile]);
    if let Some(features) = &options.features {
        c.args(["--features", features]);
    }
    let var = abi.triple.replace('-', "_");
    let clang = sdk.compiler(&format!("{}{MIN_SDK}-clang", abi.triple));
    c.env(format!("CARGO_TARGET_{}_LINKER", var.to_uppercase()), &clang)
        .env(format!("CC_{var}"), &clang)
        .env(format!("CXX_{var}"), sdk.compiler(&format!("{}{MIN_SDK}-clang++", abi.triple)))
        .env(format!("AR_{var}"), sdk.ndk_bin.join(format!("llvm-ar{}", std::env::consts::EXE_SUFFIX)));
    step(c, &format!("cargo build -p lightcraft-android --target {} --profile {}", abi.triple, options.profile))
}

struct Key {
    file: PathBuf,
    password: String,
    alias: String,
}

fn signing_key() -> Result<Key, String> {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if let Some(file) = var("LIGHTCRAFT_ANDROID_KEYSTORE") {
        let password = var("LIGHTCRAFT_ANDROID_KEYSTORE_PASSWORD").ok_or("LIGHTCRAFT_ANDROID_KEYSTORE_PASSWORD is not set")?;
        return Ok(Key { file: file.into(), password, alias: var("LIGHTCRAFT_ANDROID_KEY_ALIAS").unwrap_or_else(|| "lightcraft".into()) });
    }
    // as Android's own tools do for a debug build: a key for one's own phone, which nobody else has a use for
    let dir = std::env::home_dir().ok_or("no home folder for the signing key: set LIGHTCRAFT_ANDROID_KEYSTORE")?.join(".android");
    let key = Key { file: dir.join("lightcraft-local.keystore"), password: "android".into(), alias: "lightcraft".into() };
    if !key.file.is_file() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut c = Command::new("keytool");
        c.args(["-genkeypair", "-keyalg", "RSA", "-keysize", "4096", "-validity", "10000", "-dname", "CN=LightCraft local build", "-keystore"])
            .arg(&key.file)
            .args(["-storepass", &key.password, "-keypass", &key.password, "-alias", &key.alias]);
        step(c, &format!("keytool -genkeypair → {}", key.file.display()))?;
        println!("made a signing key: keep {} — an update must be signed with it", key.file.display());
    }
    Ok(key)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::copy(from, to).map(drop).map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))
}

/// The licence texts every LightCraft package carries (`copy_docs` in `packaging/env.sh`), into `to`.
fn copy_licences(to: &Path) -> Result<(), String> {
    for name in ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"] {
        copy(&root().join(name), &to.join(name))?;
    }
    copy(&root().join("assets/fonts/OFL-Inter.txt"), &to.join("OFL-Inter.txt"))?;
    // the fonts of storytold/craft-fonts, when the build embeds them (a relative path is from the workspace)
    let Some(fonts) = std::env::var_os("CRAFT_FONTS_DIR").filter(|dir| !dir.is_empty()) else { return Ok(()) };
    let fonts = root().join(fonts).join("fonts");
    let families = std::fs::read_dir(&fonts).map_err(|e| format!("CRAFT_FONTS_DIR: {}: {e}", fonts.display()))?;
    for family in families.flatten() {
        let licence = family.path().join("OFL.txt");
        if licence.is_file() {
            copy(&licence, &to.join(format!("OFL-{}.txt", family.file_name().to_string_lossy())))?;
        }
    }
    Ok(())
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let options = Options::parse(args)?;
    let sdk = Sdk::find()?;
    for abi in &options.abis {
        build(&sdk, *abi, &options)?;
    }

    let meta = metadata()?;
    let target = PathBuf::from(meta["target_directory"].as_str().ok_or("cargo metadata: no target_directory")?);
    let packages = meta["packages"].as_array().map(Vec::as_slice).unwrap_or_default();
    let package = packages.iter().find(|p| p["name"] == "lightcraft-android").ok_or("cargo metadata: no lightcraft-android")?;
    let version = package["version"].as_str().ok_or("cargo metadata: no version")?;
    let out = target.join("android");
    let work = out.join("build");
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    let app = root().join("apps/lightcraft-android");

    // the resources, with the project's app icon among them
    let compiled = work.join("compiled");
    std::fs::create_dir_all(&compiled).map_err(|e| format!("{}: {e}", compiled.display()))?;
    let icon = work.join("res/drawable-nodpi/app_icon.png");
    copy(&root().join("assets/app-icon/hicolor/512x512/apps/ai.storyteller.lightcraft.png"), &icon)?;
    for dir in [app.join("res"), work.join("res")] {
        let mut c = sdk.tool("aapt2");
        let name = if dir.starts_with(&work) { "icon.zip" } else { "res.zip" };
        c.args(["compile", "--dir"]).arg(&dir).arg("-o").arg(compiled.join(name));
        step(c, &format!("aapt2 compile {}", dir.display()))?;
    }
    let assets = work.join("assets");
    copy_licences(&assets.join("licences"))?;
    let unsigned = work.join("unsigned.apk");
    let mut c = sdk.tool("aapt2");
    c.args(["link", "--min-sdk-version", &MIN_SDK.to_string(), "--target-sdk-version", &TARGET_SDK.to_string()])
        .args(["--version-code", &version_code(version).to_string(), "--version-name", version])
        .arg("-I")
        .arg(&sdk.platform_jar)
        .arg("-A")
        .arg(&assets)
        .arg("--manifest")
        .arg(app.join("AndroidManifest.xml"))
        .arg("-o")
        .arg(&unsigned)
        .arg(compiled.join("res.zip"))
        .arg(compiled.join("icon.zip"));
    step(c, "aapt2 link")?;

    // The code, without the symbols a phone has no use for: stored rather than compressed, on 16 KB pages, so
    // Android maps it straight from the APK.
    let profile_dir = if options.profile == "dev" { "debug" } else { &options.profile };
    for abi in &options.abis {
        let library = format!("lib/{}/{LIBRARY}", abi.name);
        let stripped = work.join(&library);
        copy(&target.join(abi.triple).join(profile_dir).join(LIBRARY), &stripped)?;
        let mut c = Command::new(sdk.ndk_bin.join(format!("llvm-strip{}", std::env::consts::EXE_SUFFIX)));
        c.arg("--strip-unneeded").arg(&stripped);
        step(c, &format!("llvm-strip {library}"))?;
        let mut c = sdk.tool("aapt");
        // (for `add`, an empty `-0` is what stores a file: an extension there is accepted and ignored)
        c.current_dir(&work).args(["add", "-0", ""]).arg(&unsigned).arg(&library);
        step(c, &format!("aapt add {library}"))?;
    }
    let aligned = work.join("aligned.apk");
    let mut c = sdk.tool("zipalign");
    c.args(["-f", "-P", "16", "4"]).arg(&unsigned).arg(&aligned);
    step(c, "zipalign")?;
    let mut c = sdk.tool("zipalign");
    c.args(["-c", "-v", "-P", "16", "4"]).arg(&aligned);
    let report = c.output().map_err(|e| format!("zipalign -c: {e}"))?;
    libraries_stored(&String::from_utf8_lossy(&report.stdout))?;
    if options.unsigned {
        let apk = out.join("lightcraft-unsigned.apk");
        copy(&aligned, &apk)?;
        println!("{} (version {version}): no phone installs it before `apksigner` signs it", apk.display());
        return Ok(());
    }
    let apk = out.join("lightcraft.apk");
    let key = signing_key()?;
    let mut c = sdk.tool("apksigner");
    c.args(["sign", "--ks"])
        .arg(&key.file)
        .args(["--ks-key-alias", &key.alias, "--ks-pass", "env:LIGHTCRAFT_ANDROID_PASS", "--v4-signing-enabled", "false", "--out"])
        .arg(&apk)
        .arg(&aligned)
        .env("LIGHTCRAFT_ANDROID_PASS", &key.password);
    step(c, "apksigner sign")?;
    let size = std::fs::metadata(&apk).map_err(|e| format!("{}: {e}", apk.display()))?.len();
    println!("{} ({:.1} MB, version {version})", apk.display(), size as f64 / 1e6);

    if options.install {
        let adb = sdk.root.join("platform-tools").join(format!("adb{}", std::env::consts::EXE_SUFFIX));
        let mut c = Command::new(&adb);
        c.args(["install", "-r"]).arg(&apk);
        step(c, "adb install -r lightcraft.apk")?;
        let mut c = Command::new(&adb);
        c.args(["shell", "am", "start", "-n", &format!("{PACKAGE}/{ACTIVITY}")]);
        step(c, "adb shell am start")?;
    }
    Ok(())
}

/// Whether Android can map the app's libraries from the APK, by `zipalign -c -v`'s report on it. That tool calls a
/// compressed library fine, but a phone refuses to install an app whose manifest says `extractNativeLibs="false"` with
/// one (`INSTALL_FAILED_INVALID_APK`).
fn libraries_stored(report: &str) -> Result<(), String> {
    let libraries: Vec<&str> = report.lines().map(str::trim).filter(|line| line.contains(".so (")).collect();
    match libraries.iter().find(|line| !line.ends_with("(OK)")) {
        Some(line) => Err(format!("no phone would install this app: its library is not stored on a page of its own: {line}")),
        None if libraries.is_empty() => Err("the app has no library in it".to_string()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_version_updates_an_earlier_one() {
        let codes: Vec<u32> = ["0.9.12", "0.24.0", "0.24.1", "1.0.0-beta.1", "1.0.1"].iter().map(|v| version_code(v)).collect();
        assert!(codes.is_sorted_by(|a, b| a < b), "{codes:?}");
    }

    #[test]
    fn an_app_no_phone_would_install_is_refused() {
        let report = |library: &str| format!("Verifying alignment of a.apk (4)...\n   16384 {library}\nVerification successful\n");
        assert!(libraries_stored(&report("lib/arm64-v8a/liblightcraft_android.so (OK)")).is_ok());
        assert!(libraries_stored(&report("lib/arm64-v8a/liblightcraft_android.so (OK - compressed)")).is_err());
        assert!(libraries_stored(&report("assets/licences/NOTICE (OK - compressed)")).is_err());
    }

    #[test]
    fn an_unsigned_app_is_not_sent_to_a_phone() {
        assert!(Options::parse(&["--unsigned"]).is_ok_and(|o| o.unsigned));
        assert!(Options::parse(&["--unsigned", "--install"]).is_err());
    }

    #[test]
    fn the_newest_released_tools_are_used() {
        assert!(version_key("36.0.0") > version_key("9.0.0"));
        assert!(version_key("android-36") > version_key("android-9"));
        assert!(["36.0.0", "android-36", "android-37.1"].iter().all(|name| is_release(name)));
        assert!(!["37.0.0-rc1", "android-37.2-beta3", "android-36-ext19", "android-Baklava"].iter().any(|name| is_release(name)));
    }
}
