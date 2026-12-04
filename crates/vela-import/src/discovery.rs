use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use directories::BaseDirs;
use serde::Deserialize;
use vela_core::ipc::{DetectedBrowserProfile, SourceBrowserKind};

use crate::{
    DiscoveredBrowserProfile, ImportError, MAX_IMPORT_JSON_BYTES, ensure_real_dir,
    ensure_real_file_within, resolve_contained_dir,
};

#[derive(Debug, Clone)]
pub struct BrowserSearchRoot {
    pub browser: SourceBrowserKind,
    pub root_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
struct LocalState {
    profile: Option<LocalStateProfile>,
}

#[derive(Debug, Deserialize)]
struct LocalStateProfile {
    info_cache: Option<BTreeMap<String, InfoCacheEntry>>,
}

#[derive(Debug, Deserialize)]
struct InfoCacheEntry {
    name: Option<String>,
    user_name: Option<String>,
    gaia_name: Option<String>,
    profile_highlight_color: Option<i64>,
}

/// Detects external browser profiles across Chrome, Chromium, Brave, Edge, and Firefox
/// on Linux, macOS, and Windows.
pub fn detect_external_profiles() -> Vec<DiscoveredBrowserProfile> {
    let roots = default_browser_roots();
    detect_external_profiles_in_roots(&roots)
}

pub fn detect_external_profiles_in_roots(
    roots: &[BrowserSearchRoot],
) -> Vec<DiscoveredBrowserProfile> {
    let mut found = Vec::new();
    let mut counter = 1usize;

    for root in roots {
        let profiles = match root.browser {
            SourceBrowserKind::Firefox => {
                discover_firefox_profiles(&root.root_dir, &mut counter)
            }
            chromium_kind => {
                discover_chromium_profiles(chromium_kind, &root.root_dir, &mut counter)
            }
        };
        match profiles {
            Ok(items) => found.extend(items),
            Err(err) => {
                tracing::debug!(
                    browser = ?root.browser,
                    root = %root.root_dir.display(),
                    error = %err,
                    "skipping external browser root"
                );
            }
        }
    }

    found
}

fn default_browser_roots() -> Vec<BrowserSearchRoot> {
    let Some(base) = BaseDirs::new() else {
        return Vec::new();
    };

    let mut roots = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let cfg = base.config_dir();
        let home = base.home_dir();
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chrome,
            root_dir: cfg.join("google-chrome"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chromium,
            root_dir: cfg.join("chromium"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Brave,
            root_dir: cfg.join("BraveSoftware/Brave-Browser"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Edge,
            root_dir: cfg.join("microsoft-edge"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Firefox,
            root_dir: home.join(".mozilla/firefox"),
        });
    }

    #[cfg(target_os = "macos")]
    {
        let app_sup = base.data_dir();
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chrome,
            root_dir: app_sup.join("Google/Chrome"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chromium,
            root_dir: app_sup.join("Chromium"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Brave,
            root_dir: app_sup.join("BraveSoftware/Brave-Browser"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Edge,
            root_dir: app_sup.join("Microsoft Edge"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Firefox,
            root_dir: app_sup.join("Firefox"),
        });
    }

    #[cfg(target_os = "windows")]
    {
        let local = base.data_local_dir();
        let roaming = base.data_dir();
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chrome,
            root_dir: local.join("Google/Chrome/User Data"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Chromium,
            root_dir: local.join("Chromium/User Data"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Brave,
            root_dir: local.join("BraveSoftware/Brave-Browser/User Data"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Edge,
            root_dir: local.join("Microsoft/Edge/User Data"),
        });
        roots.push(BrowserSearchRoot {
            browser: SourceBrowserKind::Firefox,
            root_dir: roaming.join("Mozilla/Firefox"),
        });
    }

    roots
}

pub fn discover_chromium_profiles(
    browser: SourceBrowserKind,
    root_dir: &Path,
    counter: &mut usize,
) -> Result<Vec<DiscoveredBrowserProfile>, ImportError> {
    if !root_dir.exists() {
        return Ok(Vec::new());
    }
    let canonical_root = ensure_real_dir(root_dir)?;
    let local_state_path = canonical_root.join("Local State");
    if !local_state_path.exists() {
        return Ok(Vec::new());
    }

    ensure_real_file_within(&local_state_path, MAX_IMPORT_JSON_BYTES)?;
    let raw = fs::read_to_string(&local_state_path)?;
    let parsed: LocalState = serde_json::from_str(&raw)?;

    let Some(cache) = parsed.profile.and_then(|p| p.info_cache) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for (dir_name, entry) in cache {
        if !is_safe_single_dir_name(&dir_name) {
            tracing::warn!(dir_name = %dir_name, "ignoring suspicious Chromium profile directory name");
            continue;
        }
        let candidate = canonical_root.join(&dir_name);
        let Ok(profile_dir) = resolve_contained_dir(&canonical_root, &candidate) else {
            continue;
        };

        let display_name = entry
            .name
            .or(entry.gaia_name)
            .or(entry.user_name)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| dir_name.clone());

        let accent_color = entry.profile_highlight_color.map(argb_i64_to_hex);
        let id = format!("{}-{}", browser_slug(browser), *counter);
        *counter += 1;

        out.push(DiscoveredBrowserProfile {
            summary: DetectedBrowserProfile {
                id,
                browser,
                name: display_name,
                display_path: profile_dir.display().to_string(),
                accent_color,
            },
            profile_dir,
        });
    }

    Ok(out)
}

pub fn discover_firefox_profiles(
    root_dir: &Path,
    counter: &mut usize,
) -> Result<Vec<DiscoveredBrowserProfile>, ImportError> {
    if !root_dir.exists() {
        return Ok(Vec::new());
    }
    let canonical_root = ensure_real_dir(root_dir)?;
    let ini_path = canonical_root.join("profiles.ini");
    if !ini_path.exists() {
        return Ok(Vec::new());
    }

    ensure_real_file_within(&ini_path, MAX_IMPORT_JSON_BYTES)?;
    let raw = fs::read_to_string(&ini_path)?;

    let mut sections: Vec<FirefoxIniSection> = Vec::new();
    let mut current: Option<FirefoxIniSection> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if let Some(sec) = current.take() {
                sections.push(sec);
            }
            let section_name = &trimmed[1..trimmed.len() - 1];
            current = Some(FirefoxIniSection {
                header: section_name.to_string(),
                name: None,
                is_relative: true,
                path: None,
            });
            continue;
        }
        if let Some(sec) = current.as_mut() {
            if let Some((k, v)) = trimmed.split_once('=') {
                match k.trim() {
                    "Name" => sec.name = Some(v.trim().to_string()),
                    "IsRelative" => sec.is_relative = v.trim() != "0",
                    "Path" => sec.path = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        }
    }
    if let Some(sec) = current {
        sections.push(sec);
    }

    let mut out = Vec::new();
    for sec in sections {
        if !sec.header.starts_with("Profile") {
            continue;
        }
        let Some(raw_path) = sec.path.as_deref() else {
            continue;
        };

        let Ok(profile_dir) = resolve_firefox_profile_path(&canonical_root, raw_path, sec.is_relative)
        else {
            tracing::warn!(raw_path = %raw_path, "ignoring unsafe Firefox profile path");
            continue;
        };

        let name = sec
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| sec.header.clone());
        let id = format!("firefox-{}", *counter);
        *counter += 1;

        out.push(DiscoveredBrowserProfile {
            summary: DetectedBrowserProfile {
                id,
                browser: SourceBrowserKind::Firefox,
                name,
                display_path: profile_dir.display().to_string(),
                accent_color: None,
            },
            profile_dir,
        });
    }

    Ok(out)
}

#[derive(Debug)]
struct FirefoxIniSection {
    header: String,
    name: Option<String>,
    is_relative: bool,
    path: Option<String>,
}

fn resolve_firefox_profile_path(
    canonical_root: &Path,
    raw_path: &str,
    is_relative: bool,
) -> Result<PathBuf, ImportError> {
    if raw_path.is_empty() || raw_path.contains('\0') {
        return Err(ImportError::PathTraversal(PathBuf::from(raw_path)));
    }
    let rel = Path::new(raw_path);
    if rel.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(ImportError::PathTraversal(rel.to_path_buf()));
    }
    if is_relative && rel.is_absolute() {
        return Err(ImportError::PathTraversal(rel.to_path_buf()));
    }

    let candidate = if is_relative {
        canonical_root.join(rel)
    } else {
        rel.to_path_buf()
    };

    resolve_contained_dir(canonical_root, &candidate)
}

fn is_safe_single_dir_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

fn browser_slug(kind: SourceBrowserKind) -> &'static str {
    match kind {
        SourceBrowserKind::Chrome => "chrome",
        SourceBrowserKind::Chromium => "chromium",
        SourceBrowserKind::Brave => "brave",
        SourceBrowserKind::Edge => "edge",
        SourceBrowserKind::Firefox => "firefox",
    }
}

fn argb_i64_to_hex(argb: i64) -> String {
    let rgb = (argb as u32) & 0x00ff_ffff;
    format!("#{rgb:06x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{import_chrome_profile, import_firefox_profile};
    use rusqlite::Connection;
    use tempfile::TempDir;

    #[test]
    fn discovers_and_imports_chrome_fixture_with_traversal_protection() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("chrome-root");
        let default_dir = root.join("Default");
        std::fs::create_dir_all(&default_dir).unwrap();

        let outside_dir = tmp.path().join("outside");
        std::fs::create_dir_all(&outside_dir).unwrap();

        let local_state = r#"{
            "profile": {
                "info_cache": {
                    "Default": { "name": "Pessoal", "profile_highlight_color": -12627531 },
                    "../outside": { "name": "EvilTraversal" },
                    "Missing": { "name": "MissingDir" }
                }
            }
        }"#;
        std::fs::write(root.join("Local State"), local_state).unwrap();

        let bookmarks_json = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "name": "Barra",
                    "children": [
                        {
                            "type": "url",
                            "name": "Rust",
                            "url": "https://www.rust-lang.org/",
                            "date_added": "13350000000000000"
                        },
                        {
                            "type": "url",
                            "name": "EvilJS",
                            "url": "javascript:alert(1)",
                            "date_added": "13350000000000000"
                        }
                    ]
                }
            }
        }"#;
        std::fs::write(default_dir.join("Bookmarks"), bookmarks_json).unwrap();

        let history_db = default_dir.join("History");
        let conn = Connection::open(&history_db).unwrap();
        conn.execute_batch(
            "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER);
             INSERT INTO urls (url, title, visit_count, last_visit_time)
             VALUES ('https://docs.rs/', 'Docs.rs', 4, 13350000000000000),
                    ('file:///etc/passwd', 'Secret', 1, 13350000000000000);",
        )
        .unwrap();
        drop(conn);

        let detected = detect_external_profiles_in_roots(&[BrowserSearchRoot {
            browser: SourceBrowserKind::Chrome,
            root_dir: root,
        }]);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].summary.name, "Pessoal");
        assert!(detected[0].summary.accent_color.is_some());

        let imported = import_chrome_profile(&detected[0].profile_dir).unwrap();
        assert_eq!(imported.bookmarks.len(), 1);
        assert_eq!(imported.bookmarks[0].url, "https://www.rust-lang.org/");
        assert!(imported.bookmarks[0].created_at > 1_700_000_000);

        assert_eq!(imported.history.len(), 1);
        assert_eq!(imported.history[0].url, "https://docs.rs/");
        assert_eq!(imported.history[0].visit_count, 4);
    }

    #[test]
    fn discovers_and_imports_firefox_fixture_and_blocks_traversal() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("firefox-root");
        let valid_prof = root.join("Profiles/abc.default");
        std::fs::create_dir_all(&valid_prof).unwrap();

        let outside = tmp.path().join("outside-ff");
        std::fs::create_dir_all(&outside).unwrap();

        let ini = format!(
            "[Profile0]\nName=Main\nIsRelative=1\nPath=Profiles/abc.default\n\n\
             [Profile1]\nName=TraversalRel\nIsRelative=1\nPath=../outside-ff\n\n\
             [Profile2]\nName=TraversalAbsInRel\nIsRelative=1\nPath={}\n\n\
             [Profile3]\nName=OutsideAbs\nIsRelative=0\nPath={}\n",
            valid_prof.display(),
            outside.display()
        );
        std::fs::write(root.join("profiles.ini"), ini).unwrap();

        let places_db = valid_prof.join("places.sqlite");
        let conn = Connection::open(&places_db).unwrap();
        conn.execute_batch(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER);
             CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, title TEXT, dateAdded INTEGER);
             INSERT INTO moz_places (id, url, title, visit_count, last_visit_date) VALUES
                (1, 'https://mozilla.org/', 'Mozilla', 3, 1710000000000000),
                (2, 'javascript:alert(1)', 'Bad', 1, 1710000000000000);
             INSERT INTO moz_bookmarks (id, type, fk, parent, title, dateAdded) VALUES
                (10, 2, NULL, NULL, 'Dev', 1710000000000000),
                (11, 1, 1, 10, 'Mozilla Bookmark', 1710000000000000),
                (12, 1, 2, 10, 'Bad Bookmark', 1710000000000000);",
        )
        .unwrap();
        drop(conn);

        let detected = detect_external_profiles_in_roots(&[BrowserSearchRoot {
            browser: SourceBrowserKind::Firefox,
            root_dir: root,
        }]);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].summary.name, "Main");

        let imported = import_firefox_profile(&detected[0].profile_dir).unwrap();
        assert_eq!(imported.bookmarks.len(), 1);
        assert_eq!(imported.bookmarks[0].url, "https://mozilla.org/");
        assert_eq!(imported.bookmarks[0].folder, "Dev");
        assert_eq!(imported.bookmarks[0].created_at, 1_710_000_000);

        assert_eq!(imported.history.len(), 1);
        assert_eq!(imported.history[0].url, "https://mozilla.org/");
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlink_in_chrome_and_firefox_discovery() {
        let tmp = TempDir::new().unwrap();
        let real_prof = tmp.path().join("real-prof");
        std::fs::create_dir_all(&real_prof).unwrap();

        let root = tmp.path().join("chrome-root");
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(&real_prof, root.join("Default")).unwrap();
        std::fs::write(
            root.join("Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"Symlinked"}}}}"#,
        )
        .unwrap();

        let detected = detect_external_profiles_in_roots(&[BrowserSearchRoot {
            browser: SourceBrowserKind::Chrome,
            root_dir: root,
        }]);
        assert!(detected.is_empty());
    }
}
