// (build.rs reads this file too)

/// This app's name.
pub const NAME: &str = "PhoneCraft";
/// The app it is made from, as the code, its messages and their translations name it.
pub const ORIGINAL: &str = "LightCraft";

/// `text` with this app's name for the original's, whatever ending a language gives it ("LightCraftin"). A name
/// that is part of a path or a file's name stays: that folder or file is really called so.
pub fn renamed(text: &str) -> std::borrow::Cow<'_, str> {
    let mut out = String::new();
    let mut done = 0;
    for (at, name) in text.match_indices(ORIGINAL) {
        let mut after = text[at + name.len()..].chars();
        let (next, second) = (after.next(), after.next());
        let in_a_path = text[..at].ends_with(['/', '\\']) || matches!(next, Some('/' | '\\'));
        let in_a_file_name = next.is_some_and(|c| c.is_ascii_uppercase()) || (next == Some('.') && second.is_some_and(|c| c.is_ascii_lowercase()));
        if !in_a_path && !in_a_file_name {
            out.push_str(&text[done..at]);
            out.push_str(NAME);
            done = at + name.len();
        }
    }
    if done == 0 {
        return text.into();
    }
    out.push_str(&text[done..]);
    out.into()
}
