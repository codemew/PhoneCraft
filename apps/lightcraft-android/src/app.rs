//! The host: opens the window and the library, hands Android's screen, fingers and Back to the
//! interface, and saves as Android may end the app at any time.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui_wgpu::{self, WgpuConfiguration, WgpuSetup};
use lightcraft_engine::{Session, gpu};
use lightcraft_ui_egui::panels::library_problem::{Launch, LibraryProblem, launch_plan, missing_library_reason, remember_default_library};
use lightcraft_ui_egui::panels::notices::{self, Notice};
use lightcraft_ui_egui::{LightcraftApp, Services, brand, touch};
use winit::error::EventLoopError;
use winit::event_loop::EventLoop;
use winit::platform::android::EventLoopBuilderExtAndroid as _;
use winit::platform::android::activity::AndroidApp;

use crate::early::NotBeforeTheWindow;
use crate::prefs::{self, Writer};
use crate::{java, screen};

/// The library's folder in shared storage: it outlives the app when that is removed.
const LIBRARY: &str = "Pictures/PhoneCraft Library";
/// What it was called before the app had its own name.
const EARLIER_LIBRARY: &str = "Pictures/LightCraft Library";
/// How often a session waiting for the storage permission looks whether it came.
const PERMISSION_CHECK: Duration = Duration::from_millis(500);
/// How long after the permission the storage itself may still refuse the app.
const STORAGE_WAIT: Duration = Duration::from_secs(10);
/// How often the file browser, while it is open, looks for a card reader or drive that was plugged in.
const PLACES_CHECK: Duration = Duration::from_secs(2);
/// How long the work in progress may take to stop as the app ends.
const EXIT_WAIT: Duration = Duration::from_secs(3);
/// How long after a change of the screen its bars may still move.
const SETTLING: Duration = Duration::from_secs(5);

/// Run the app until it is left for good.
pub fn run(android: AndroidApp) {
    crate::logcat::init();
    java::init(&android);
    let folders = Folders::set_up(&android);
    let quitting = watch_for_the_end(android.clone());
    match open(android, folders) {
        // (why it ended, if something failed, is in eframe's log line)
        Ok(()) => log::info!("the window is closed"),
        Err(e) => log::error!("the window couldn't be opened: {e}"),
    }
    // android-activity now finishes the activity; the process goes with it
    quitting.store(true, Ordering::Relaxed);
}

/// Open the window, and return once it is closed.
fn open(android: AndroidApp, folders: Folders) -> Result<(), EventLoopError> {
    let event_loop = EventLoop::<eframe::UserEvent>::with_user_event().with_android_app(android.clone()).build()?;
    let host = Box::new(move |cc: &eframe::CreationContext<'_>| {
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        Ok(Box::new(Host::new(cc, android, folders)?) as Box<dyn eframe::App>)
    });
    let options = eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, wgpu_options: graphics(), ..Default::default() };
    let mut app = NotBeforeTheWindow::new(eframe::create_native(brand::NAME, options, host, &event_loop));
    event_loop.run_app(&mut app)
}

/// End the process once Android has closed the activity. A second start in the same process would
/// find the graphics and the library of the first one already shut down, and winit doesn't pass
/// the closing on, so without this the closed app would hold its library until Android cleans up.
fn watch_for_the_end(android: AndroidApp) -> Arc<AtomicBool> {
    let quitting = Arc::new(AtomicBool::new(false));
    let soon = quitting.clone();
    let watch = move || {
        loop {
            std::thread::sleep(if soon.load(Ordering::Relaxed) { Duration::from_millis(50) } else { Duration::from_secs(1) });
            if java::is_closed(&android) {
                java::end_process();
                return;
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("activity-watch".into()).spawn(watch) {
        log::warn!("the end of the activity can't be watched for: {e}");
    }
    quitting
}

/// Where the app keeps its things.
struct Folders {
    settings: PathBuf,
    /// The top of the phone's shared storage.
    storage: PathBuf,
}

impl Folders {
    /// Tell the engine, which looks for its folders as on Linux, where they are here: photos in shared
    /// storage, settings and models in the app's own folder, everything it can make again in the cache.
    fn set_up(android: &AndroidApp) -> Folders {
        let own = android.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
        // (`files` and `cache` are neighbours in the app's folder)
        let cache = own.parent().map_or_else(|| own.join("cache"), |app| app.join("cache"));
        let storage = java::shared_storage().map_or_else(|| PathBuf::from("/storage/emulated/0"), PathBuf::from);
        let temporary = cache.join("tmp");
        for folder in [&own, &cache, &temporary] {
            if let Err(e) = std::fs::create_dir_all(folder) {
                log::warn!("{}: {e}", folder.display());
            }
        }
        for (name, folder) in [
            ("HOME", &storage),
            ("XDG_CONFIG_HOME", &own.join("config")),
            ("XDG_DATA_HOME", &own.join("data")),
            ("XDG_CACHE_HOME", &cache),
            ("TMPDIR", &temporary),
        ] {
            java::set_env(name, &folder.to_string_lossy());
        }
        let settings = lightcraft_engine::config::config_dir().unwrap_or_else(|| own.join("config/lightcraft")).join("ui.json");
        Folders { settings, storage }
    }

    fn library(&self) -> PathBuf {
        let earlier = self.storage.join(EARLIER_LIBRARY);
        if lightcraft_engine::library::is_library(&earlier) { earlier } else { self.storage.join(LIBRARY) }
    }

    /// Whether the storage lets the app work where the library goes.
    fn let_us_in(&self) -> bool {
        self.library().parent().is_some_and(|pictures| std::fs::create_dir_all(pictures).and_then(|()| std::fs::read_dir(pictures)).is_ok())
    }
}

/// The places photos are at, for Local and the file browser.
fn places(android: &AndroidApp, storage: &Path) -> Vec<(String, String)> {
    let in_storage = |name: &str, folder: &str| (name.to_string(), storage.join(folder).to_string_lossy().into_owned());
    let mut places: Vec<_> = [("Camera", "DCIM/Camera"), ("Pictures", "Pictures"), ("Downloads", "Download")]
        .into_iter()
        .map(|(name, folder)| in_storage(name, folder))
        .filter(|(_, path)| Path::new(path).is_dir())
        .collect();
    places.push(("Phone".to_string(), storage.to_string_lossy().into_owned()));
    // a card reader or a drive on the USB port
    places.extend(java::volumes(android).into_iter().filter(|v| !v.primary).map(|v| (v.name, v.path)));
    places
}

/// The window's graphics, set up so that photos can be developed on the same device
/// (`gpu::offer_window_device`): that needs the phone's own buffer limits, not wgpu's defaults, as
/// a 24-megapixel photo is a 275 MiB buffer.
fn graphics() -> WgpuConfiguration {
    let mut config = eframe::NativeOptions::default().wgpu_options;
    if let WgpuSetup::CreateNew(new) = &mut config.wgpu_setup {
        new.instance_descriptor.backends = gpu::backend::window_backends();
        new.instance_descriptor.backend_options = gpu::backend::backend_options();
        new.instance_descriptor.flags = gpu::backend::instance_flags_from_env(new.instance_descriptor.flags);
        new.device_descriptor = Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
            label: Some("lightcraft window"),
            required_limits: adapter.limits(),
            ..Default::default()
        });
    }
    config
}

/// Draws the photos the GPU developed without a detour over the processor.
struct WindowTextures {
    device: eframe::wgpu::Device,
    queue: eframe::wgpu::Queue,
    renderer: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
}

impl WindowTextures {
    fn offer(window: &egui_wgpu::RenderState, ctx: &egui::Context) -> WindowTextures {
        let ctx = ctx.clone();
        gpu::offer_window_device(window.device.clone(), window.queue.clone(), window.adapter.get_info(), move || ctx.request_repaint());
        WindowTextures { device: window.device.clone(), queue: window.queue.clone(), renderer: window.renderer.clone() }
    }
}

impl lightcraft_ui_egui::render::ScreenTextures for WindowTextures {
    fn show(
        &mut self,
        frame: &lightcraft_engine::media::ScreenFrame,
        id: Option<egui::TextureId>,
        options: egui::TextureOptions,
    ) -> Option<egui::TextureId> {
        let filter = |f: egui::TextureFilter| match f {
            egui::TextureFilter::Nearest => eframe::wgpu::FilterMode::Nearest,
            egui::TextureFilter::Linear => eframe::wgpu::FilterMode::Linear,
        };
        let sampler = eframe::wgpu::SamplerDescriptor {
            label: Some("lightcraft view"),
            mag_filter: filter(options.magnification),
            min_filter: filter(options.minification),
            ..Default::default()
        };
        let view = frame.texture.create_view(&Default::default());
        let mut renderer = self.renderer.write();
        Some(match id {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture_with_sampler_options(&self.device, &view, sampler, id);
                id
            }
            None => renderer.register_native_texture_with_sampler_options(&self.device, &view, sampler),
        })
    }

    fn free(&mut self, id: egui::TextureId) {
        self.renderer.write().free_texture(&id);
    }

    fn read(&self, frame: &lightcraft_engine::media::ScreenFrame) -> Option<egui::ColorImage> {
        gpu::read_texture(&self.device, &self.queue, &frame.texture, frame.width, frame.height)
            .inspect_err(|e| log::warn!("a view can't be read back: {e}"))
            .ok()
            .map(|image| egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], image.data.as_flattened()))
    }
}

fn services(android: &AndroidApp) -> Services {
    Services {
        open_url: Some(Box::new({
            let android = android.clone();
            move |url: &str| java::open_url(&android, url)
        })),
        ask_for_files: Some(Box::new({
            let android = android.clone();
            move || java::ask_for_files(&android)
        })),
        // the screen stays on while an export or a merge the person waits for runs
        keep_awake: Some(Box::new({
            let android = android.clone();
            move |why: Option<&str>| {
                java::keep_screen_on(&android, why.is_some());
                true
            }
        })),
        publish_new: lightcraft_engine::export::Disk::native().publish_new,
        write_shared: Some(Arc::new(lightcraft_engine::export::write_file)),
        write: Some(Box::new(lightcraft_engine::export::write_file)),
        write_new: Some(Box::new(lightcraft_engine::export::write_file_new)),
        png: Some(Box::new(|img: &lightcraft_raster::Rgba8| {
            lightcraft_codecs::encode_png(&lightcraft_codecs::EncodeImage::rgba8(img), &lightcraft_codecs::EncodeMeta::default()).unwrap_or_default()
        })),
        ..Default::default()
    }
}

/// A session on this phone's files, with no library open yet.
fn session() -> Session {
    let mut session = Session::new()
        .with_fs()
        .with_default_denoise_models()
        .with_default_map_cache()
        .with_system_clock()
        .with_default_lens_database()
        .with_lens_auto_download()
        .with_default_sam3_model();
    session.face_models_dir = lightcraft_engine::config::default_face_models_dir();
    session.slide_templates_dir = lightcraft_engine::config::config_dir().map(|d| d.join(lightcraft_engine::slide_template::DIR_NAME));
    session
}

/// Open the library at `dir` in `session`; what is wrong when it can't be.
fn open_library(session: &mut Session, dir: &Path, remembered: bool) -> Option<LibraryProblem> {
    let path = dir.to_string_lossy();
    if remembered && let Some(why) = missing_library_reason(dir) {
        // (Try Again must not make an empty one there either)
        return Some(LibraryProblem { existing_only: true, ..LibraryProblem::new(path, why) });
    }
    match session.open_library(dir, false) {
        Ok(report) => {
            log::info!("library {path}: {} log records replayed", report.replayed);
            keep_out_of_the_gallery(dir);
            None
        }
        Err(e) => {
            log::error!("can't open library {path}: {e}");
            Some(LibraryProblem::new(path, e.to_string()))
        }
    }
}

/// The library's thumbnails and previews are pictures too: without this file every one of them shows
/// up in the phone's Gallery. The photos copied into the library are left out with them.
fn keep_out_of_the_gallery(library: &Path) {
    let mark = library.join(".nomedia");
    if !mark.exists()
        && let Err(e) = std::fs::write(&mark, b"")
    {
        log::warn!("{}: {e}", mark.display());
    }
}

struct Host {
    app: LightcraftApp,
    android: AndroidApp,
    folders: Folders,
    writer: Writer,
    /// Settings couldn't be saved, and the window said so.
    failing: bool,
    textures: Option<WindowTextures>,
    /// Waiting for the storage permission since it was last looked for.
    asked: Option<Instant>,
    /// The launch that opened the default library, until it is remembered.
    first_library: Option<Launch>,
    /// When the places photos can be at were last listed.
    places: Option<Instant>,
    /// When the storage permission was first seen given.
    granted: Option<Instant>,
    /// The window, the part of it clear of the system's bars and the scale of the last frame, and when that changed.
    seen: ([i32; 2], [i32; 4], f32),
    changed: Instant,
}

impl Host {
    fn new(cc: &eframe::CreationContext<'_>, android: AndroidApp, folders: Folders) -> Result<Host, String> {
        let window = cc.wgpu_render_state.as_ref();
        if let Some(window) = window {
            window.device.on_uncaptured_error(Arc::new(|e| log::error!("window: {e}")));
            log::info!("graphics: {:?}", window.adapter.get_info());
        }
        let textures = window.map(|w| WindowTextures::offer(w, &cc.egui_ctx));
        let (saved, warning) = match prefs::load(&folders.settings) {
            Ok(saved) => (saved, None),
            Err(why) => (None, Some(why)),
        };
        let mut app = LightcraftApp::new(session(), services(&android));
        app.try_install_framework(&cc.egui_ctx)?;
        app.ui = saved.unwrap_or_default();
        // updates come as a new APK: there is nothing here that could install one
        app.set_startup_update_check(false);
        lightcraft_ui_egui::i18n::set_language(app.ui.language);
        app.notices.extend(warning.map(|text| Notice::new(notices::SETTINGS_FILE_PROBLEM, text)));
        app.gpu_notice = true;
        app.disk_space_notice = true;
        app.touch = Some(touch::Gestures::new(java::hold_seconds().unwrap_or(touch::HOLD_SECS), {
            let android = android.clone();
            move || java::buzz(&android)
        }));
        lightcraft_ui_egui::file_browser::install(&mut app);
        let writer = Writer::new(folders.settings.clone(), &app.ui);
        let mut host = Host {
            app,
            android,
            folders,
            writer,
            failing: false,
            textures,
            asked: None,
            first_library: None,
            places: None,
            granted: None,
            seen: Default::default(),
            changed: Instant::now(),
        };
        if java::may_use_files() {
            host.open_at_launch();
        } else {
            let library = host.folders.library().to_string_lossy().into_owned();
            host.app.library_problem = Some(LibraryProblem::needs_access(library));
            host.asked = Some(Instant::now());
        }
        Ok(host)
    }

    /// Open the library last used, or the default one.
    fn open_at_launch(&mut self) {
        java::ask_for_photo_places(&self.android);
        self.list_places();
        let default = self.folders.library();
        let launch = launch_plan(false, None, None, Some(&self.app.ui.settings), || Some(default));
        self.app.library_problem = match &launch {
            Launch::Ask => Some(LibraryProblem::choose_later(&self.app.ui.settings)),
            Launch::Open { dir: Some(dir), remembered, .. } => open_library(&mut self.app.session, dir, *remembered),
            Launch::Open { dir: None, .. } => None,
        };
        if self.app.library_problem.is_none() {
            lightcraft_ui_egui::panels::empty_library::open_on_empty_library(&mut self.app);
            self.first_library = Some(launch);
        }
    }

    fn list_places(&mut self) {
        self.places = Some(Instant::now());
        self.app.services.local_places = Some(places(&self.android, &self.folders.storage));
    }

    /// The storage permission is given on a page of the system's settings, outside the app: look for it.
    fn wait_for_access(&mut self, ctx: &egui::Context) {
        let Some(last) = self.asked else { return };
        if last.elapsed() >= PERMISSION_CHECK {
            self.asked = Some(Instant::now());
            if java::may_use_files() {
                // (the storage may follow the permission a moment later)
                let granted = *self.granted.get_or_insert_with(Instant::now);
                if self.folders.let_us_in() || granted.elapsed() >= STORAGE_WAIT {
                    self.asked = None;
                    self.app.library_problem = None;
                    self.open_at_launch();
                }
            }
        }
        ctx.request_repaint_after(PERMISSION_CHECK);
    }

    /// The default library becomes the one last opened once it is on disk, as on the desktop.
    fn remember_first_library(&mut self) {
        let Some(launch) = &self.first_library else { return };
        let Some(dir) = self.app.session.library.as_ref().filter(|l| l.on_disk).map(|l| l.dir.clone()) else {
            self.first_library = None;
            return;
        };
        if lightcraft_engine::library::is_library(&dir) {
            if let Some(dir) = dir.to_str() {
                remember_default_library(&mut self.app.ui.settings, launch, dir);
            }
            self.first_library = None;
        }
    }

    fn save_settings(&mut self, ctx: Option<&egui::Context>) {
        // (a session that promised to save nothing)
        if self.app.library_problem.as_ref().is_some_and(LibraryProblem::saves_nothing) {
            return;
        }
        let saved = match ctx {
            Some(ctx) => self.writer.tick(&self.app.ui, ctx),
            None => self.writer.save(&self.app.ui),
        };
        match saved {
            Ok(()) => self.failing = false,
            Err(e) => {
                if !self.failing {
                    log::warn!("{e}");
                    self.app.notices.push(Notice::new(notices::SETTINGS_NOT_SAVED, format!("{e}. LightCraft keeps trying.")));
                }
                self.failing = true;
            }
        }
    }
}

impl eframe::App for Host {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::from_rgb(12, 12, 12).to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.app.drain_ui_completions(ctx);
        // (nothing else on a phone sets egui's zoom)
        if let (Some(now), Some(said)) = (java::density(&self.android), raw.viewport().native_pixels_per_point) {
            ctx.set_zoom_factor(now / said);
        }
        let scale = ctx.pixels_per_point();
        if let Some(window) = self.android.native_window() {
            let content = self.android.content_rect();
            let (size, clear) = ([window.width(), window.height()], [content.left, content.top, content.right, content.bottom]);
            raw.safe_area_insets = Some(screen::edges(size, clear).insets(scale));
            if self.seen != (size, clear, scale) {
                self.seen = (size, clear, scale);
                self.changed = Instant::now();
            }
        }
        // the keyboard slides in and out without an event, and after a fold the bars settle without one: look again
        // for a while, or for as long as something is typed in
        if ctx.egui_wants_keyboard_input() || self.changed.elapsed() < SETTLING {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // this may be the last frame before Android puts the app away
        if raw.events.contains(&egui::Event::WindowFocused(false)) {
            self.save_settings(None);
        }
        let is_back = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::BrowserBack, .. });
        let pressed = raw.events.iter().any(|e| is_back(e) && matches!(e, egui::Event::Key { pressed: true, repeat: false, .. }));
        raw.events.retain(|e| !is_back(e));
        if pressed && !touch::back(&mut self.app, ctx, raw) {
            self.save_settings(None);
            java::leave(&self.android);
        }
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.drain_ui_completions(ctx);
        self.wait_for_access(ctx);
        if lightcraft_ui_egui::file_browser::is_open(&self.app) && self.places.is_none_or(|at| at.elapsed() >= PLACES_CHECK) {
            self.list_places();
            ctx.request_repaint_after(PLACES_CHECK);
        }
        self.app.logic(ctx);
        self.remember_first_library();
        self.save_settings(Some(ctx));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.perf.host_frame_ms = frame.info().cpu_usage.map(|s| f64::from(s) * 1000.0);
        if gpu::on_window_device()
            && let Some(textures) = self.textures.take()
        {
            self.app.renderer.set_screen_textures(Box::new(textures));
        }
        self.app.ui(ui);
    }

    fn on_exit(&mut self) {
        self.app.sync_settings_at_exit();
        self.remember_first_library();
        self.save_settings(None);
        if let Err(e) = self.app.session.close_library() {
            log::error!("saving the library failed: {e}");
        }
        self.app.shutdown(EXIT_WAIT);
    }
}
