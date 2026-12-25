//! LightCraft's own file and folder chooser, for hosts whose system has none that answers with a
//! path (Android). [`install`] makes it the host's [`pick::Picker`]: every command that asks for a
//! file, a folder or a place to save, and every "Choose…" button ([`pick::here`]), opens this
//! window instead of a native dialog.
//!
//! It is made for fingers: one tall row per file, folders opened with one tap, and the places
//! photos are usually in ([`crate::Services::local_places`]) one tap away. Folders are read on a
//! worker, since a camera folder with thousands of photos can take a while.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use craft::theme::TypeRole;
use egui::{Align2, RichText, vec2};

use crate::i18n::{tr, tr_format};
use crate::pick::{PickKind, PickRequest};
use crate::theme::Tokens;
use crate::{LightcraftApp, Services};

const WINDOW_ID: &str = "file-browser";
/// The window's width where there is room for it.
const WIDTH: f32 = 560.0;
/// A row's height: as tall as a finger needs.
const ROW: f32 = 44.0;

struct Asked {
    request: PickRequest,
    reply: Sender<Vec<String>>,
}

/// The host's file chooser: what was asked for and the window that is up.
pub struct FileBrowser {
    asked: Receiver<Asked>,
    waiting: VecDeque<Asked>,
    open: Option<Window>,
    /// The folder the last window was in, where the next one starts.
    last: Option<PathBuf>,
    /// The buttons waiting for an answer ([`crate::pick::here`]).
    pub(crate) here: Vec<(&'static str, Receiver<Vec<String>>)>,
}

/// One file or folder in the list.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    folder: bool,
    modified: Option<std::time::SystemTime>,
    bytes: u64,
}

enum Listing {
    Reading(Receiver<Result<Vec<Entry>, String>>),
    Read(Vec<Entry>),
    Failed(String),
}

struct Window {
    request: PickRequest,
    reply: Sender<Vec<String>>,
    folder: PathBuf,
    listing: Listing,
    /// The names chosen in `folder`.
    chosen: BTreeSet<String>,
    /// [`PickKind::Save`]: the file's name.
    name: String,
    /// The name being typed for a new folder.
    new_folder: Option<String>,
    /// Why the last thing asked for couldn't be done.
    problem: Option<String>,
    /// Save was used on a file that is already there: the next one replaces it.
    replace: bool,
}

/// Answer `app`'s file dialogs with this browser.
pub fn install(app: &mut LightcraftApp) {
    let (ask, asked) = channel();
    let s = &mut app.services;
    s.picker = Some(Box::new(move |request| {
        let (reply, answer) = channel();
        ask.send(Asked { request, reply }).map_err(|_| "the file browser is gone".to_string())?;
        Ok(answer)
    }));
    // Commands and buttons that ask whether the host has a dialog look at these. The browser
    // answers through `picker`, so none of them is called.
    s.pick_files = Some(Box::new(Vec::new));
    s.pick_folder = Some(Box::new(|| None));
    s.pick_lightroom_catalog = Some(Box::new(|| None));
    s.pick_denoise_model = Some(Box::new(|_| Vec::new()));
    s.pick_preset_files = Some(Box::new(Vec::new));
    s.save_preset_file = Some(Box::new(|_| None));
    s.pick_tracklog = Some(Box::new(Vec::new));
    s.pick_keyword_list = Some(Box::new(Vec::new));
    s.save_keyword_list = Some(Box::new(|_| None));
    s.pick_curve_preset_files = Some(Box::new(Vec::new));
    s.save_curve_preset_file = Some(Box::new(|_| None));
    s.pick_slideshow_templates = Some(Box::new(Vec::new));
    s.pick_print_templates = Some(Box::new(Vec::new));
    app.file_browser = Some(FileBrowser { asked, waiting: VecDeque::new(), open: None, last: None, here: Vec::new() });
}

/// Whether the browser's window is up.
pub fn is_open(app: &LightcraftApp) -> bool {
    app.file_browser.as_ref().is_some_and(|b| b.open.is_some())
}

/// The places the window offers, as (translated name, folder).
fn places(services: &Services) -> Vec<(String, PathBuf)> {
    match &services.local_places {
        Some(places) => places.iter().map(|(name, path)| (tr(name).to_string(), PathBuf::from(path))).collect(),
        None => lightcraft_engine::library::home_folder().map(|home| (tr("Home").to_string(), home)).into_iter().collect(),
    }
}

/// What is in `folder`: folders by name, then the files the request takes, newest first. Hidden
/// ones are left out.
fn read(folder: &Path, extensions: Option<&'static [&'static str]>) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        // (one that vanished meanwhile, or whose name isn't text, can't be chosen)
        let Ok(entry) = entry else { continue };
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') {
            continue;
        }
        // (following links, as opening the file would)
        let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
        let folder = meta.is_dir();
        if folder || extensions.is_none_or(|e| takes(&name, e)) {
            entries.push(Entry { name, folder, modified: meta.modified().ok(), bytes: meta.len() });
        }
    }
    entries.sort_by(|a, b| {
        b.folder.cmp(&a.folder).then_with(|| if a.folder { std::cmp::Ordering::Equal } else { b.modified.cmp(&a.modified) }).then_with(|| {
            let key = |e: &Entry| e.name.to_lowercase();
            key(a).cmp(&key(b))
        })
    });
    Ok(entries)
}

fn takes(name: &str, extensions: &[&str]) -> bool {
    extensions.is_empty()
        || Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|takes| takes.eq_ignore_ascii_case(e)))
}

/// The folder above `folder`, unless it leads out of every place: above a phone's storage there is
/// nothing an app may read.
fn above(folder: &Path, places: &[(String, PathBuf)]) -> Option<PathBuf> {
    let parent = folder.parent()?;
    let inside = |f: &Path| places.iter().any(|(_, place)| f.starts_with(place));
    (inside(parent) || !inside(folder)).then(|| parent.to_path_buf())
}

/// `folder` as the window names it: from the outermost place that holds it ("Phone / DCIM / Camera").
fn shown_path(folder: &Path, places: &[(String, PathBuf)]) -> String {
    let outermost = places.iter().filter(|(_, p)| folder.starts_with(p)).min_by_key(|(_, p)| p.components().count());
    let Some((name, place)) = outermost else { return folder.display().to_string() };
    let below = folder.strip_prefix(place).map(|p| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>());
    std::iter::once(name.clone()).chain(below.unwrap_or_default()).collect::<Vec<_>>().join(" / ")
}

/// Whether `name` can name one file in a folder.
fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

impl Window {
    fn new(asked: Asked, folder: PathBuf) -> Window {
        let name = asked.request.file_name.clone().unwrap_or_default();
        let mut w = Window {
            request: asked.request,
            reply: asked.reply,
            folder: PathBuf::new(),
            listing: Listing::Read(Vec::new()),
            chosen: BTreeSet::new(),
            name,
            new_folder: None,
            problem: None,
            replace: false,
        };
        w.go(folder);
        w
    }

    fn extensions(&self) -> Option<&'static [&'static str]> {
        self.request.filter.as_ref().map(|(_, e)| *e)
    }

    /// Show `folder`.
    fn go(&mut self, folder: PathBuf) {
        self.folder = folder.clone();
        self.chosen.clear();
        self.new_folder = None;
        self.problem = None;
        self.replace = false;
        let extensions = self.extensions();
        let (tell, told) = channel();
        let worker = std::thread::Builder::new().name("file-browser".into()).spawn(move || {
            // (the window may have moved on: nobody listens then)
            let _ = tell.send(read(&folder, extensions));
        });
        self.listing = match worker {
            Ok(_) => Listing::Reading(told),
            Err(e) => Listing::Failed(e.to_string()),
        };
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Listing::Reading(told) = &self.listing else { return };
        self.listing = match told.try_recv() {
            Ok(Ok(entries)) => Listing::Read(entries),
            Ok(Err(e)) => Listing::Failed(e),
            Err(TryRecvError::Disconnected) => Listing::Failed(tr("The folder couldn't be read").to_string()),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
                return;
            }
        };
        ctx.request_repaint();
    }

    fn entries(&self) -> &[Entry] {
        match &self.listing {
            Listing::Read(entries) => entries,
            _ => &[],
        }
    }

    /// A tap on the entry called `name`.
    fn tap(&mut self, name: String, folder: bool) {
        if folder {
            return self.go(self.folder.join(name));
        }
        match self.request.kind {
            PickKind::Files => {
                if !self.chosen.remove(&name) {
                    self.chosen.insert(name);
                }
            }
            PickKind::File => self.chosen = BTreeSet::from([name]),
            // saving over an existing file starts from its name
            PickKind::Save => {
                self.name = name;
                self.replace = false;
            }
            PickKind::Folder => {}
        }
    }

    /// The paths to answer with, or what is missing first.
    fn answer(&mut self) -> Option<Vec<String>> {
        let paths: Vec<PathBuf> = match self.request.kind {
            PickKind::Folder => vec![self.folder.clone()],
            PickKind::Files | PickKind::File => self.chosen.iter().map(|name| self.folder.join(name)).collect(),
            PickKind::Save => {
                let mut name = self.name.trim().to_string();
                if !is_file_name(&name) {
                    self.problem = Some(tr("That name can't be used for a file").to_string());
                    return None;
                }
                if let Some(first) = self.extensions().filter(|e| !takes(&name, e)).and_then(|e| e.first()) {
                    name = format!("{name}.{first}");
                }
                let path = self.folder.join(&name);
                if !self.replace && path.exists() {
                    self.replace = true;
                    self.problem = Some(tr_format!("{name} is already in this folder. Replace it?", name = name));
                    return None;
                }
                vec![path]
            }
        };
        let paths: Option<Vec<String>> = paths.into_iter().map(|p| p.into_os_string().into_string().ok()).collect();
        if paths.is_none() {
            self.problem = Some(tr("That name can't be used for a file").to_string());
        }
        paths.filter(|p| !p.is_empty())
    }

    fn make_folder(&mut self) {
        let Some(name) = self.new_folder.as_deref().map(|n| n.trim().to_string()) else { return };
        if !is_file_name(&name) {
            self.problem = Some(tr("That name can't be used for a folder").to_string());
            return;
        }
        let path = self.folder.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => self.go(path),
            Err(e) => self.problem = Some(format!("{} {e}", tr("The folder couldn't be made:"))),
        }
    }
}

/// What a button or row of the window asked for.
enum Act {
    Go(PathBuf),
    Tap(String, bool),
    All,
    NewFolder,
    MakeFolder,
    Answer,
    Cancel,
}

/// Draw the window while something waits for a file.
pub(crate) fn show(app: &mut LightcraftApp, ctx: &egui::Context) {
    let Some(mut browser) = app.file_browser.take() else { return };
    browser.waiting.extend(browser.asked.try_iter());
    let places = places(&app.services);
    if browser.open.is_none()
        && let Some(asked) = browser.waiting.pop_front()
    {
        let start = browser.last.clone().filter(|f| f.is_dir()).or_else(|| places.first().map(|(_, p)| p.clone()));
        browser.open = Some(Window::new(asked, start.unwrap_or_else(|| PathBuf::from("/"))));
    }
    if let Some(window) = browser.open.as_mut() {
        window.poll(ctx);
        let act = draw(ctx, window, &places);
        let mut done = None;
        match act {
            Some(Act::Go(folder)) => window.go(folder),
            Some(Act::Tap(name, folder)) => window.tap(name, folder),
            Some(Act::All) => {
                let all: BTreeSet<String> = window.entries().iter().filter(|e| !e.folder).map(|e| e.name.clone()).collect();
                window.chosen = if window.chosen.len() == all.len() { BTreeSet::new() } else { all };
            }
            Some(Act::NewFolder) => {
                window.new_folder = match window.new_folder {
                    Some(_) => None,
                    None => Some(String::new()),
                };
                window.problem = None;
            }
            Some(Act::MakeFolder) => window.make_folder(),
            Some(Act::Answer) => done = window.answer(),
            Some(Act::Cancel) => done = Some(Vec::new()),
            None => {}
        }
        if let Some(paths) = done {
            browser.last = Some(window.folder.clone());
            let _ = window.reply.send(paths);
            browser.open = None;
            ctx.request_repaint();
        }
    }
    app.file_browser = Some(browser);
}

fn draw(ctx: &egui::Context, window: &mut Window, places: &[(String, PathBuf)]) -> Option<Act> {
    use craft::ui::runtime::overlay::CloseReason;
    let t = Tokens::get(ctx);
    let mut act = None;
    let kind = window.request.kind;
    let title = window.request.title.clone().unwrap_or_else(|| {
        tr(match kind {
            PickKind::Files => "Choose Files",
            PickKind::File => "Choose a File",
            PickKind::Folder => "Choose a Folder",
            PickKind::Save => "Save As",
        })
        .to_string()
    });
    let list_height = (ctx.content_rect().height() - 330.0).clamp(ROW * 3.0, ROW * 11.0);
    // both closures of the window read and change it
    let state = std::cell::RefCell::new(&mut *window);
    let done = std::cell::RefCell::new(&mut act);
    let shown = crate::panels::library_problem::blocking_window(
        ctx,
        WINDOW_ID,
        crate::dialogs::STACK_BROWSER,
        &title,
        WIDTH,
        |ui| {
            let mut window = state.borrow_mut();
            if let Some(a) = body(ui, &t, &mut window, places, list_height) {
                **done.borrow_mut() = Some(a);
            }
        },
        |ui| {
            let window = state.borrow();
            let n = window.chosen.len();
            let (ok, enabled) = match kind {
                PickKind::Folder => (tr("Choose This Folder").to_string(), !matches!(window.listing, Listing::Failed(_))),
                PickKind::Files if n > 0 => (tr_format!("Open {n}", n = n), true),
                PickKind::Files | PickKind::File => (tr("Open").to_string(), n > 0),
                PickKind::Save => (tr(if window.replace { "Replace" } else { "Save" }).to_string(), !window.name.trim().is_empty()),
            };
            for (id, label, enabled, a) in
                [("fileBrowserCancel", tr("Cancel").to_string(), true, Act::Cancel), ("fileBrowserOk", ok, enabled, Act::Answer)]
            {
                if crate::panels::library_problem::action_button(ui, WINDOW_ID, id, &label, enabled) {
                    **done.borrow_mut() = Some(a);
                }
            }
        },
    );
    if let Some((closed, response)) = shown {
        crate::widgets::announce_dialog(ctx, &response, crate::widgets::Modal::Window);
        // Escape, and with it Android's Back: up one folder at a time would trap a person deep in a tree
        if act.is_none() && closed == Some(CloseReason::Escape) {
            act = Some(Act::Cancel);
        }
    }
    act
}

fn body(ui: &mut egui::Ui, t: &Tokens, window: &mut Window, places: &[(String, PathBuf)], list_height: f32) -> Option<Act> {
    let mut act = None;
    let real = crate::panels::detail::host::live(ui);
    ui.horizontal_wrapped(|ui| {
        for (i, (name, folder)) in places.iter().enumerate() {
            if crate::widgets::text_button(ui, &format!("fileBrowserPlace:{i}"), name, window.folder == *folder).clicked() {
                act = Some(Act::Go(folder.clone()));
            }
        }
    });
    ui.horizontal(|ui| {
        let up = above(&window.folder, places);
        ui.add_enabled_ui(up.is_some(), |ui| {
            if crate::widgets::text_button(ui, "fileBrowserUp", "Up", false).clicked()
                && let Some(up) = up.clone()
            {
                act = Some(Act::Go(up));
            }
        });
        let path = shown_path(&window.folder, places);
        let r = ui.add(egui::Label::new(RichText::new(path).font(Tokens::role(ui, TypeRole::BodyStrong)).color(t.text)).truncate());
        crate::widgets::register(ui, "label:fileBrowserFolder", r.rect);
    });
    egui::ScrollArea::vertical()
        .id_salt((WINDOW_ID, &window.folder))
        .max_height(list_height)
        .min_scrolled_height(list_height)
        .auto_shrink(false)
        .show_rows(ui, ROW, window.entries().len().max(1), |ui, rows| {
            let note = match &window.listing {
                Listing::Reading(_) => Some(tr("Reading the folder…").to_string()),
                Listing::Failed(e) => Some(format!("{} {e}", tr("This folder can't be read:"))),
                Listing::Read(entries) if entries.is_empty() => Some(
                    tr(if window.request.kind == PickKind::Folder { "This folder is empty" } else { "Nothing to open in this folder" }).to_string(),
                ),
                Listing::Read(_) => None,
            };
            if let Some(note) = note {
                let r = ui.label(RichText::new(note).color(t.text_dim));
                ui.ctx().accesskit_node_builder(r.id, |node| node.set_live(egui::accesskit::Live::Polite));
                return;
            }
            for i in rows {
                let Some(entry) = window.entries().get(i) else { continue };
                if row(ui, t, i, entry, window.chosen.contains(&entry.name)) {
                    act = Some(Act::Tap(entry.name.clone(), entry.folder));
                }
            }
        });
    if window.request.kind == PickKind::Save {
        let r = crate::text_field::TextField::singleline("field:fileBrowserName", &mut window.name)
            .label(tr("File name"))
            .hint(tr("File name"))
            .width(f32::INFINITY)
            .show(ui);
        if r.response.changed() {
            window.replace = false;
            window.problem = None;
        }
    }
    if let Some(name) = window.new_folder.as_mut() {
        ui.horizontal(|ui| {
            let r = crate::text_field::TextField::singleline("field:fileBrowserNewFolder", name)
                .label(tr("New folder name"))
                .hint(tr("New folder name"))
                .width((ui.available_width() - 90.0).max(100.0))
                .show(ui);
            let make = crate::widgets::text_button(ui, "fileBrowserMakeFolder", "Create", false).clicked();
            if make || r.ending == Some(crate::text_field::Ending::Return) {
                act = Some(Act::MakeFolder);
            }
        });
    }
    ui.horizontal(|ui| {
        match window.request.kind {
            PickKind::Files => {
                if crate::widgets::text_button(ui, "fileBrowserAll", "Select All", false).clicked() {
                    act = Some(Act::All);
                }
            }
            PickKind::Folder | PickKind::Save => {
                if crate::widgets::text_button(ui, "fileBrowserNewFolder", "New Folder", window.new_folder.is_some()).clicked() {
                    act = Some(Act::NewFolder);
                }
            }
            PickKind::File => {}
        }
        let files = window.entries().iter().filter(|e| !e.folder).count();
        if files > 0 {
            let text = if files == 1 { tr("1 file here").to_string() } else { tr_format!("{n} files here, newest first", n = files) };
            ui.label(RichText::new(text).font(Tokens::role(ui, TypeRole::Caption)).color(t.text_dim));
        }
    });
    if let Some(problem) = &window.problem {
        let r = ui.add(egui::Label::new(RichText::new(problem).color(t.caution)).wrap());
        ui.ctx().accesskit_node_builder(r.id, |node| node.set_live(egui::accesskit::Live::Polite));
    }
    act.filter(|_| real)
}

/// One file or folder; whether it was tapped.
fn row(ui: &mut egui::Ui, t: &Tokens, i: usize, entry: &Entry, chosen: bool) -> bool {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW));
    let mut clicked = false;
    if crate::panels::detail::host::live(ui) {
        let spec = crate::panels::detail::host::Target::new(entry.name.clone()).selected(chosen);
        let out = crate::panels::detail::host::target(ui, ("file-browser-row", i), rect, spec);
        crate::widgets::register_response(format!("fileBrowserRow:{i}"), rect, &out.response);
        clicked = out.clicked();
        let fill = if chosen { Some(t.tool_active) } else { out.response.hovered().then_some(t.hover) };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, 4.0, fill);
        }
    }
    let pad = craft::ui::runtime::env::Env::of(ui).tokens.space.pad.regular;
    let icon = egui::Rect::from_center_size(egui::pos2(rect.left() + pad + 10.0, rect.center().y), vec2(20.0, 20.0));
    let picture = if chosen {
        crate::icons::Icon::Check
    } else if entry.folder {
        crate::icons::Icon::Folder
    } else {
        crate::icons::Icon::Photos
    };
    crate::icons::paint(ui.painter(), icon, picture, if chosen { t.text } else { t.icon });
    let size = (!entry.folder).then(|| crate::panels::denoise::mb(Some(entry.bytes)));
    let caption = Tokens::role(ui, TypeRole::Caption);
    let right = size.map_or(rect.right() - pad, |size| {
        ui.painter().text(egui::pos2(rect.right() - pad, rect.center().y), Align2::RIGHT_CENTER, size, caption, t.text_dim).left() - pad
    });
    let left = icon.right() + pad;
    let mut job = egui::text::LayoutJob::simple_singleline(entry.name.clone(), Tokens::role(ui, TypeRole::Body), t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(20.0));
    let text = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(left, rect.center().y - text.size().y / 2.0), text, t.text);
    clicked
}

#[cfg(test)]
mod tests;
