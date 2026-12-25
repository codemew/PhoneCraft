use super::*;
use crate::headless::Headless;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A folder with a camera's folder in it: two raws, a note and a hidden file.
fn photos(tag: &str) -> Dir {
    let root = std::env::temp_dir().join(format!("lc-file-browser-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Camera")).unwrap();
    std::fs::create_dir_all(root.join(".thumbnails")).unwrap();
    let day = |n: u64| std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(n * 86_400);
    for (name, at) in [("a.DNG", 1), ("b.dng", 2), ("notes.txt", 3), (".hidden.dng", 4)] {
        let file = std::fs::File::create(root.join(name)).unwrap();
        file.set_modified(day(at)).unwrap();
    }
    Dir(root)
}

fn names(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn a_folder_lists_its_folders_then_the_files_that_can_be_opened_newest_first() {
    let dir = photos("read");
    assert_eq!(names(&read(&dir.0, Some(&["dng"])).unwrap()), ["Camera", "b.dng", "a.DNG"]);
    assert_eq!(names(&read(&dir.0, None).unwrap()), ["Camera", "notes.txt", "b.dng", "a.DNG"], "all of it, to choose a folder by");
    assert!(read(&dir.0.join("gone"), None).is_err());
}

/// Above a phone's shared storage is nothing an app may read, so Up ends there.
#[test]
fn up_stops_at_the_outermost_place() {
    let places = [("Camera".to_string(), PathBuf::from("/s/0/DCIM/Camera")), ("Phone".to_string(), PathBuf::from("/s/0"))];
    let up = |p: &str| above(Path::new(p), &places);
    assert_eq!(up("/s/0/DCIM/Camera"), Some("/s/0/DCIM".into()));
    assert_eq!(up("/s/0"), None);
    assert_eq!(up("/elsewhere/deep"), Some("/elsewhere".into()));
    assert_eq!(shown_path(Path::new("/s/0/DCIM/Camera"), &places), "Phone / DCIM / Camera");
}

fn app(dir: &Dir) -> Headless {
    let services = Services { png: None, local_places: Some(vec![("Photos".into(), dir.0.to_string_lossy().into_owned())]), ..Default::default() };
    let mut app = LightcraftApp::new(lightcraft_engine::Session::new().with_fs(), services);
    install(&mut app);
    Headless::new(app, [416.0, 657.0], 1.0)
}

/// Asks for `request` as a command would, and waits until the folder is on screen.
fn ask(h: &mut Headless, request: PickRequest) -> Receiver<Vec<String>> {
    let answer = h.app.services.picker.as_mut().unwrap()(request).unwrap();
    // (the first frames may draw nothing yet)
    step_until(h, "the window never opened", is_open);
    wait(h);
    answer
}

/// Waits until the folder on screen, if the window is still there, is read.
fn wait(h: &mut Headless) {
    step_until(h, "the folder was never read", |app| {
        let browser = app.file_browser.as_ref().unwrap();
        !browser.open.as_ref().is_some_and(|w| matches!(w.listing, Listing::Reading(_)))
    });
    for _ in 0..4 {
        h.step();
    }
}

fn step_until(h: &mut Headless, or: &str, done: impl Fn(&LightcraftApp) -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.step();
        if done(&h.app) {
            break;
        }
        assert!(std::time::Instant::now() < end, "{or}");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn click(h: &mut Headless, id: &str) {
    let r = h.request("ui.clickWidget", serde_json::json!({"id": id}), std::time::Duration::from_secs(10));
    assert_eq!(r["ok"], true, "{id}: {r}");
    wait(h);
}

#[test]
fn files_are_chosen_with_a_tap_each_and_answered_together() {
    let dir = photos("files");
    let mut h = app(&dir);
    let answer = ask(&mut h, PickRequest::files(None, "Photos", &["dng"]));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
    for id in ["button:fileBrowserOk", "button:fileBrowserCancel", "fileBrowserRow:2"] {
        let r = h.app.widgets.iter().find(|(w, _)| w == id).unwrap_or_else(|| panic!("no {id}")).1;
        assert!(screen.contains_rect(r), "{id} {r} is on the folded screen");
    }
    click(&mut h, "fileBrowserRow:1");
    click(&mut h, "fileBrowserRow:2");
    click(&mut h, "button:fileBrowserOk");
    let chosen: Vec<PathBuf> = answer.try_recv().unwrap().into_iter().map(PathBuf::from).collect();
    assert_eq!(chosen, [dir.0.join("a.DNG"), dir.0.join("b.dng")]);
    assert!(!is_open(&h.app));
}

#[test]
fn a_folder_is_entered_with_a_tap_and_chosen_with_the_button() {
    let dir = photos("folder");
    let mut h = app(&dir);
    let answer = ask(&mut h, PickRequest::folder("Choose"));
    click(&mut h, "fileBrowserRow:0");
    click(&mut h, "button:fileBrowserOk");
    assert_eq!(answer.try_recv().unwrap(), [dir.0.join("Camera").to_string_lossy()]);
    // the next one starts where this one ended
    let answer = ask(&mut h, PickRequest::folder("Choose"));
    click(&mut h, "button:fileBrowserCancel");
    assert_eq!(answer.try_recv().unwrap(), Vec::<String>::new(), "a cancel answers with nothing");
}

/// Saving onto a file that is there asks first: Android has no dialog that would.
#[test]
fn saving_adds_the_extension_and_asks_before_it_replaces_a_file() {
    let dir = photos("save");
    std::fs::write(dir.0.join("look.lccurve"), "mine").unwrap();
    let mut h = app(&dir);
    let answer = ask(&mut h, PickRequest::save("Save", "Curves", &["lccurve"], "look"));
    click(&mut h, "button:fileBrowserOk");
    assert!(answer.try_recv().is_err() && is_open(&h.app), "it asks");
    click(&mut h, "button:fileBrowserOk");
    assert_eq!(answer.try_recv().unwrap(), [dir.0.join("look.lccurve").to_string_lossy()]);
    assert_eq!(std::fs::read_to_string(dir.0.join("look.lccurve")).unwrap(), "mine", "the browser writes nothing itself");
}
