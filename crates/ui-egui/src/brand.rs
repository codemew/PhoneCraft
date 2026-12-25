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

    /// Text drawn without a lookup would still name the original: an update of LightCraft's may bring some.
    #[test]
    fn no_window_calls_the_app_by_the_originals_name() {
        use crate::headless::Headless;
        use crate::i18n::Locale;
        use crate::state::Dialog;
        let mut dialogs = vec![Dialog::About, Dialog::WhatsNew, Dialog::Shortcuts, Dialog::LightroomCatalog { folder: "/a".into(), catalog: None }];
        dialogs.push(Dialog::SamModel { then: None, error: None });
        dialogs.push(Dialog::LensDatabase { dir: "/a".into(), mirrors: Vec::new() });
        dialogs.extend((0..6).map(|page| Dialog::Welcome { page }));
        dialogs.extend(crate::dialogs::settings::TABS.iter().map(|(tab, _)| Dialog::Settings { tab: (*tab).into() }));
        let app = crate::LightcraftApp::new(lightcraft_engine::Session::new(), crate::Services { png: None, ..Default::default() });
        // (tall, so that what a dialog would scroll to is drawn too)
        let mut h = Headless::new(app, [1300.0, 2400.0], 1.0);
        for language in [Locale::En, Locale::De] {
            h.app.ui.language = language;
            crate::i18n::set_language(language);
            for dialog in &dialogs {
                h.app.ui.dialog = Some(dialog.clone());
                let mut renames = false;
                for _ in 0..4 {
                    h.step();
                }
                for text in h.painted_text() {
                    renames |= text.contains(NAME);
                    let credit = text.contains("ArtCraft") && matches!(dialog, Dialog::About);
                    assert!(credit || renamed(&text) == text, "{dialog:?} in {language:?}: {text}");
                }
                assert!(renames || !matches!(dialog, Dialog::About | Dialog::WhatsNew), "{dialog:?} in {language:?} names the app");
            }
        }
        crate::i18n::set_language(Locale::En);
    }

    #[test]
    fn a_value_in_a_message_keeps_its_name() {
        assert_eq!(filled("Album {name}", "Album LightCraft".into()), "Album LightCraft");
        let failed = crate::i18n::startup_failed_message("no display", Some("/logs/LightCraft/log.txt")).1;
        assert!(failed.starts_with("PhoneCraft") && failed.contains("/logs/LightCraft/log.txt"), "{failed}");
    }
}
