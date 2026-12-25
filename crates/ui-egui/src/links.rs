//! This project's links (Help menu, About dialog, documentation).

/// This app's source repository.
pub const GITHUB: &str = "https://github.com/codemew/PhoneCraft";
/// The user documentation (docs/ in the repository).
pub const HELP: &str = "https://github.com/codemew/PhoneCraft/tree/main/docs";
/// Where feedback and bug reports go: a change of ours is nothing the original's authors could answer for.
pub const FEEDBACK: &str = "https://github.com/codemew/PhoneCraft/issues/new";
/// The app this one is made from.
pub const ORIGINAL: &str = "https://github.com/storytold/lightcraft";

/// (UI command id, menu label, URL) for each link, in Help-menu order.
pub const LINKS: &[(&str, &str, &str)] =
    &[("app.help", "LightCraft Help", HELP), ("app.github", "LightCraft on GitHub", GITHUB), ("app.feedback", "Send Feedback…", FEEDBACK)];

/// The URL behind a link command id.
pub fn url_of(cmd: &str) -> Option<&'static str> {
    LINKS.iter().find(|(id, _, _)| *id == cmd).map(|(_, _, u)| *u)
}

/// Open `url` in the user's browser (through the host's `open_url` service).
pub fn open(app: &mut crate::LightcraftApp, url: &str) -> Result<serde_json::Value, String> {
    let open = app.services.open_url.as_mut().ok_or("can't open links here")?;
    open(url)?;
    Ok(serde_json::json!({ "url": url }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_https_and_lead_to_this_project() {
        for (id, label, url) in LINKS {
            assert!(url.starts_with(GITHUB) && url.starts_with("https://"), "{id}");
            assert!(!label.is_empty());
            assert_eq!(url_of(id), Some(*url));
        }
    }
}
