//! KDE legacy state cleanup.
//!
//! Older Mestlauch builds registered shortcuts directly through KGlobalAccel
//! using the `open-launcher` and `shortcut-N` action ids. KGlobalAccel keeps
//! those assignments in `kglobalshortcutsrc` even after the registering app
//! exits, and its `isGlobalShortcutAvailable` check still reports their chords
//! as taken. That makes the KDE GlobalShortcuts consent dialog show a conflict
//! and disable its OK button for our new portal shortcuts. Remove only those
//! legacy ids once we start using the portal so accepted bindings are clean.

const SERVICE: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const INTERFACE: &str = "org.kde.KGlobalAccel";
const COMPONENT: &str = "mestlauch";
const COMPONENT_PATH: &str = "/component/mestlauch";
const COMPONENT_INTERFACE: &str = "org.kde.kglobalaccel.Component";

type RawShortcutInfo = (
    String,
    String,
    String,
    String,
    String,
    String,
    Vec<i32>,
    Vec<i32>,
);

pub fn cleanup_legacy_shortcuts() {
    if !is_kde_session() {
        return;
    }
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return;
    };
    let Ok(reply) = connection.call_method(
        Some(SERVICE),
        COMPONENT_PATH,
        Some(COMPONENT_INTERFACE),
        "allShortcutInfos",
        &(),
    ) else {
        return;
    };
    let Ok(shortcuts) = reply.body().deserialize::<Vec<RawShortcutInfo>>() else {
        return;
    };
    for (unique_name, ..) in shortcuts {
        if !is_legacy_shortcut_id(&unique_name) {
            continue;
        }
        let _ = connection.call_method(
            Some(SERVICE),
            PATH,
            Some(INTERFACE),
            "unregister",
            &(COMPONENT, unique_name.as_str()),
        );
    }
}

fn is_legacy_shortcut_id(id: &str) -> bool {
    id == "open-launcher"
        || id
            .strip_prefix("shortcut-")
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_kde_session() -> bool {
    if std::env::var_os("KDE_FULL_SESSION").is_some() {
        return true;
    }
    ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .any(|value| {
            value
                .split(':')
                .any(|part| part.eq_ignore_ascii_case("kde") || part.eq_ignore_ascii_case("plasma"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_the_previous_kglobalaccel_ids() {
        assert!(is_legacy_shortcut_id("open-launcher"));
        assert!(is_legacy_shortcut_id("shortcut-1"));
        assert!(is_legacy_shortcut_id("shortcut-12"));
        assert!(!is_legacy_shortcut_id("shortcut-"));
        assert!(!is_legacy_shortcut_id("shortcut-abc"));
        assert!(!is_legacy_shortcut_id("launcher-alt-space"));
        assert!(!is_legacy_shortcut_id("entry-cmd-clipboard-history-alt-v"));
    }
}
