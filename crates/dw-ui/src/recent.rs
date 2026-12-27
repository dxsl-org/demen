//! Lightweight offline JSON persistence for recently opened `.demen` documents
//! and user UI preferences (`settings.json`).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 12;

/// Persisted user UI preferences (`appearance` theme key and outline sidebar visibility).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPreferences {
    pub appearance: String,
    pub show_outline: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            appearance: "cellos_light".to_owned(),
            show_outline: true,
        }
    }
}

/// Returns the sibling `settings.json` path corresponding to `recent_file`.
pub fn settings_file_for_recent(recent_file: &Path) -> PathBuf {
    recent_file.with_file_name("settings.json")
}

/// Returns the default config file path for Demen's UI preferences.
pub fn default_settings_file() -> Option<PathBuf> {
    default_recent_file().map(|p| settings_file_for_recent(&p))
}

/// Loads UI preferences from `path`, falling back to defaults if missing or corrupt.
pub fn load_preferences_from(path: &Path) -> UiPreferences {
    let Ok(text) = std::fs::read_to_string(path) else {
        return UiPreferences::default();
    };
    serde_json::from_str::<UiPreferences>(&text).unwrap_or_default()
}

/// Saves UI preferences cleanly as pretty JSON to `path`.
pub fn save_preferences_to(path: &Path, prefs: &UiPreferences) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = std::fs::write(path, json);
    }
}

/// Loads UI preferences from the user's default Demen config directory.
pub fn load_preferences() -> UiPreferences {
    default_settings_file()
        .map(|p| load_preferences_from(&p))
        .unwrap_or_default()
}

/// Saves UI preferences into the user's default Demen config directory.
pub fn save_preferences(prefs: &UiPreferences) {
    if let Some(path) = default_settings_file() {
        save_preferences_to(&path, prefs);
    }
}

/// Returns the portable `data/recent.json` path when `portable.flag` sits next to `exe_path`.
pub fn portable_recent_file_for_exe(exe_path: &Path) -> Option<PathBuf> {
    let dir = exe_path.parent()?;
    if dir.join("portable.flag").is_file() {
        Some(dir.join("data").join("recent.json"))
    } else {
        None
    }
}

/// Resolves the non-portable config path from environment variables for Windows, Linux, or macOS.
pub fn config_recent_file(
    appdata: Option<&OsStr>,
    xdg: Option<&OsStr>,
    home: Option<&OsStr>,
    is_macos: bool,
) -> Option<PathBuf> {
    if let Some(appdata) = appdata.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(appdata).join("demen").join("recent.json"));
    }
    if let Some(xdg) = xdg.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("demen").join("recent.json"));
    }
    home.filter(|v| !v.is_empty()).map(|home| {
        if is_macos {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("demen")
                .join("recent.json")
        } else {
            PathBuf::from(home)
                .join(".config")
                .join("demen")
                .join("recent.json")
        }
    })
}

/// Returns the default config file path for Demen's recent-files list.
pub fn default_recent_file() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(portable) = portable_recent_file_for_exe(&exe)
    {
        return Some(portable);
    }
    let appdata = std::env::var_os("APPDATA");
    let xdg = std::env::var_os("XDG_CONFIG_HOME");
    let home = std::env::var_os("HOME");
    config_recent_file(
        appdata.as_deref(),
        xdg.as_deref(),
        home.as_deref(),
        cfg!(target_os = "macos"),
    )
}

/// Loads up to 12 recent document paths from `path`, ignoring missing or corrupt files.
pub fn load_recent_from(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(mut list) = serde_json::from_str::<Vec<String>>(&text) else {
        return Vec::new();
    };
    list.truncate(MAX_RECENT);
    list
}

/// Persists `paths` (truncated to 12 entries) cleanly as JSON.
pub fn save_recent_to(path: &Path, paths: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let slice = if paths.len() > MAX_RECENT {
        &paths[..MAX_RECENT]
    } else {
        paths
    };
    if let Ok(json) = serde_json::to_string_pretty(slice) {
        let _ = std::fs::write(path, json);
    }
}

/// Inserts `doc_path` at the front of `config_file` and returns the updated list.
pub fn record_recent_in(config_file: &Path, doc_path: &Path) -> Vec<String> {
    let entry = doc_path.to_string_lossy().into_owned();
    let mut items = load_recent_from(config_file);
    items.retain(|existing| !same_path(existing, &entry));
    items.insert(0, entry);
    items.truncate(MAX_RECENT);
    save_recent_to(config_file, &items);
    items
}

/// Loads recent paths from the user's default Demen config directory.
pub fn load_recent_paths() -> Vec<String> {
    default_recent_file()
        .map(|p| load_recent_from(&p))
        .unwrap_or_default()
}

/// Records `doc_path` into the user's default recent-files list.
pub fn record_recent_path(doc_path: &Path) -> Vec<String> {
    match default_recent_file() {
        Some(cfg) => record_recent_in(&cfg, doc_path),
        None => vec![doc_path.to_string_lossy().into_owned()],
    }
}

fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_mode_uses_data_dir_beside_exe_when_flag_present() {
        let base = std::env::temp_dir().join(format!("demen-portable-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let exe = base.join("demen.exe");
        std::fs::write(&exe, b"").unwrap();

        assert_eq!(portable_recent_file_for_exe(&exe), None);

        std::fs::write(base.join("portable.flag"), b"portable\n").unwrap();
        assert_eq!(
            portable_recent_file_for_exe(&exe),
            Some(base.join("data").join("recent.json"))
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn config_recent_file_handles_windows_linux_and_macos() {
        let appdata = OsStr::new(r"C:\Users\Admin\AppData\Roaming");
        assert_eq!(
            config_recent_file(Some(appdata), None, None, false),
            Some(PathBuf::from(appdata).join("demen").join("recent.json"))
        );

        let xdg = OsStr::new("/home/alice/.xdg");
        let home = OsStr::new("/home/alice");
        assert_eq!(
            config_recent_file(None, Some(xdg), Some(home), false),
            Some(PathBuf::from(xdg).join("demen").join("recent.json"))
        );
        assert_eq!(
            config_recent_file(None, Some(OsStr::new("")), Some(home), false),
            Some(
                PathBuf::from(home)
                    .join(".config")
                    .join("demen")
                    .join("recent.json")
            )
        );

        let mac_home = OsStr::new("/Users/alice");
        assert_eq!(
            config_recent_file(None, None, Some(mac_home), true),
            Some(
                PathBuf::from(mac_home)
                    .join("Library")
                    .join("Application Support")
                    .join("demen")
                    .join("recent.json")
            )
        );
    }
}
