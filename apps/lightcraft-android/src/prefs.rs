//! The app settings (`<config>/ui.json`, the file the desktop app keeps), read at launch and
//! written every second while they change.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use lightcraft_ui_egui::{UiState, docking};

/// How often changed settings are written while the app is in use.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// The settings at `path`; `None` when there are none yet. An unreadable file is an error, set
/// aside under another name first so that the next save cannot lose what is in it.
pub fn load(path: &Path) -> Result<Option<UiState>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("The app settings couldn't be read: {e}. Defaults are used.")),
    };
    match decode(&bytes) {
        Ok(ui) => Ok(Some(ui)),
        Err(e) => {
            let keep = path.with_extension("json.damaged");
            let kept = match std::fs::rename(path, &keep) {
                Ok(()) => format!("The file was kept as {}.", keep.display()),
                Err(e) => format!("The file couldn't be set aside ({e})."),
            };
            Err(format!("The app settings are damaged ({e}). Defaults are used. {kept}"))
        }
    }
}

fn decode(bytes: &[u8]) -> Result<UiState, String> {
    let mut saved: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let fields = saved.as_object_mut().ok_or("settings must be an object")?;
    docking::drop_outdated(fields);
    // a panel arrangement that no longer fits this version starts again from the default
    let arrangement = fields.get("docking").cloned().map(serde_json::from_value::<Option<docking::Workspace>>);
    if arrangement.is_some_and(|saved| !saved.is_ok_and(|w| w.is_none_or(|w| docking::validate(&w).is_ok()))) {
        fields.remove("docking");
    }
    lightcraft_ui_egui::startup::migrate_legacy_seen_version(fields);
    serde_json::from_value::<UiState>(saved).map(UiState::sanitized).map_err(|e| e.to_string())
}

/// Writes the settings when they changed.
pub struct Writer {
    path: PathBuf,
    written: Vec<u8>,
    checked: Option<std::time::Instant>,
    /// A frame to look again in is asked for.
    again: bool,
}

impl Writer {
    /// `ui` is what the file holds now (or the defaults, which are not written until they change).
    pub fn new(path: PathBuf, ui: &UiState) -> Self {
        Writer { path, written: docking::encode_prefs(ui).unwrap_or_default(), checked: None, again: false }
    }

    /// Save every second while frames are drawn, and once more after the last of them: Android stops
    /// drawing the moment the app leaves the screen and may end it there.
    pub fn tick(&mut self, ui: &UiState, ctx: &egui::Context) -> Result<(), String> {
        if let Some(wait) = self.checked.and_then(|at| SAVE_EVERY.checked_sub(at.elapsed())) {
            if !self.again {
                self.again = true;
                ctx.request_repaint_after(wait);
            }
            return Ok(());
        }
        self.again = false;
        self.checked = Some(std::time::Instant::now());
        self.save(ui)
    }

    /// Write `ui` if it changed since the last write: a new file renamed over the old one, so that
    /// a phone that runs out of battery or space leaves one of the two whole.
    pub fn save(&mut self, ui: &UiState) -> Result<(), String> {
        let bytes = docking::encode_prefs(ui).map_err(|e| e.to_string())?;
        if bytes == self.written {
            return Ok(());
        }
        let new = self.path.with_extension("json.tmp");
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut file = std::fs::File::create(&new)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            std::fs::rename(&new, &self.path)
        };
        write().map_err(|e| format!("Saving the app settings failed: {e}"))?;
        self.written = bytes;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Writer, load};
    use lightcraft_ui_egui::UiState;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lightcraft-android-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_come_back_after_the_system_ends_the_app() {
        let dir = folder("prefs");
        let path = dir.join("settings").join("ui.json");
        assert!(load(&path).unwrap().is_none());
        let mut ui = UiState::default();
        let mut writer = Writer::new(path.clone(), &ui);
        writer.save(&ui).unwrap();
        assert!(!path.exists(), "unchanged defaults are not written");
        ui.settings.library_path = "/storage/emulated/0/Pictures/Mine".into();
        writer.save(&ui).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().settings.library_path, ui.settings.library_path);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn damaged_settings_are_kept_and_say_so() {
        let dir = folder("damaged");
        let path = dir.join("ui.json");
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(load(&path).is_err());
        let kept = std::fs::read_dir(&dir).unwrap().flatten().any(|f| std::fs::read(f.path()).unwrap() == b"{ not json");
        assert!(kept, "the damaged file is still there under some name");
        assert!(load(&path).unwrap().is_none(), "the next launch starts from the defaults");
        let _ = std::fs::remove_dir_all(dir);
    }
}
