//! The name on the screen. PhoneCraft is made from LightCraft and takes its updates (`docs/upstream.md`), so the
//! code, its English messages and their translations go on saying LightCraft: renaming them would make every
//! update collide with thousands of lines. The name changes here instead, where [`crate::i18n`] hands a message
//! out and where a message of the engine is drawn as it comes.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;

mod names;
pub use names::{NAME, ORIGINAL, renamed};

/// [`renamed`] for a looked-up message, which lives as long as the text it was looked up by.
pub(crate) fn message(text: &str) -> &str {
    if !text.contains(ORIGINAL) {
        return text;
    }
    // (kept for good: they are the app's own few messages that name it)
    thread_local! {
        static RENAMED: RefCell<HashMap<String, &'static str>> = RefCell::default();
    }
    RENAMED.with_borrow_mut(|kept| {
        if let Some(known) = kept.get(text) {
            return *known;
        }
        match renamed(text) {
            Cow::Borrowed(same) => same,
            Cow::Owned(new) => {
                let new: &'static str = new.leak();
                kept.insert(text.to_owned(), new);
                new
            }
        }
    })
}

/// [`renamed`] for a message with values filled in, when it is its `template` that names the app: a photo or an
/// album in it may be called anything.
pub(crate) fn filled(template: &str, text: String) -> String {
    if template.contains(ORIGINAL) { renamed(&text).into_owned() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_changes_in_sentences_but_not_in_paths_and_file_names() {
        for (from, to) in [
            ("About LightCraft", "About PhoneCraft"),
            ("Tietoja LightCraftista", "Tietoja PhoneCraftista"),
            ("Meta's terms, not LightCraft's. LightCraft keeps trying.", "Meta's terms, not PhoneCraft's. PhoneCraft keeps trying."),
            ("LightCraft无法打开", "PhoneCraft无法打开"),
        ] {
            assert_eq!(renamed(from), to);
            assert_eq!(message(from), to);
        }
        for same in ["/home/ann/Pictures/LightCraft Library", r"C:\LightCraft\a.jpg", "a `LightCraftData` folder", "LightCraft.app", "Photos"] {
            assert_eq!(renamed(same), same);
        }
    }

    #[test]
    fn a_value_in_a_message_keeps_its_name() {
        assert_eq!(filled("Album {name}", "Album LightCraft".into()), "Album LightCraft");
        let failed = crate::i18n::startup_failed_message("no display", Some("/logs/LightCraft/log.txt")).1;
        assert!(failed.starts_with("PhoneCraft") && failed.contains("/logs/LightCraft/log.txt"), "{failed}");
    }
}
