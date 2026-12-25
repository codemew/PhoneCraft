//! The log goes to Android's (`adb logcat -s RustStdoutStderr`): android-activity sends this
//! process's standard error there.

struct Logcat;

impl log::Log for Logcat {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        // the window and graphics layers report every frame below a warning
        metadata.level() <= if metadata.target().starts_with("lightcraft") { log::Level::Info } else { log::Level::Warn }
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("{:<5} {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

pub fn init() {
    // (already set when Android starts the activity again in a process it kept)
    if log::set_logger(&Logcat).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}
