use std::fs;
use std::path::Path;

use serde::Deserialize;
use vela_core::url_policy::is_allowed_import_url;
use vela_storage::{ImportedBookmark, ImportedHistoryEntry};

use crate::{
    ImportError, ImportedProfileData, MAX_IMPORT_JSON_BYTES, ensure_real_dir,
    ensure_real_file_within, open_sqlite_readonly_copy,
};

const WEBKIT_TO_UNIX_EPOCH_SECS: i64 = 11_644_473_600;

#[derive(Debug, Deserialize)]
struct BookmarksFile {
    roots: Option<BookmarkRoots>,
}

#[derive(Debug, Deserialize)]
struct BookmarkRoots {
    bookmark_bar: Option<BookmarkNode>,
    other: Option<BookmarkNode>,
    synced: Option<BookmarkNode>,
}

#[derive(Debug, Deserialize)]
struct BookmarkNode {
    #[serde(rename = "type")]
    node_type: Option<String>,
    name: Option<String>,
    url: Option<String>,
    date_added: Option<String>,
    children: Option<Vec<BookmarkNode>>,
}

/// Converts Chrome/WebKit timestamp (microseconds since 1601-01-01 UTC) to Unix seconds.
pub fn webkit_micros_to_unix_secs(webkit_micros: i64) -> i64 {
    if webkit_micros <= 0 {
        return 0;
    }
    ((webkit_micros / 1_000_000) - WEBKIT_TO_UNIX_EPOCH_SECS).max(0)
}

/// Imports bookmarks (`Bookmarks` JSON) and history (`History` SQLite) from a
/// Chromium-family profile directory without ever accessing credential/cookie files.
pub fn import_chrome_profile(profile_dir: &Path) -> Result<ImportedProfileData, ImportError> {
    let canonical_dir = ensure_real_dir(profile_dir)?;
    let mut data = ImportedProfileData::default();

    let bookmarks_path = canonical_dir.join("Bookmarks");
    if bookmarks_path.exists() {
        ensure_real_file_within(&bookmarks_path, MAX_IMPORT_JSON_BYTES)?;
        let raw = fs::read_to_string(&bookmarks_path)?;
        let parsed: BookmarksFile = serde_json::from_str(&raw)?;
        if let Some(roots) = parsed.roots {
            if let Some(node) = roots.bookmark_bar {
                collect_bookmarks(&node, "Barra de Favoritos", &mut data.bookmarks);
            }
            if let Some(node) = roots.other {
                collect_bookmarks(&node, "Outros Favoritos", &mut data.bookmarks);
            }
            if let Some(node) = roots.synced {
                collect_bookmarks(&node, "Sincronizados", &mut data.bookmarks);
            }
        }
    }

    let history_path = canonical_dir.join("History");
    if history_path.exists() {
        let (_tmp, conn) = open_sqlite_readonly_copy(&history_path, "History")?;
        let mut stmt = conn.prepare(
            "SELECT url, COALESCE(title, ''), COALESCE(visit_count, 1), COALESCE(last_visit_time, 0)
             FROM urls",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;

        for row in rows {
            let (raw_url, title, visit_count, last_visit_time) = row?;
            let Ok(validated) = is_allowed_import_url(&raw_url) else {
                continue;
            };
            data.history.push(ImportedHistoryEntry {
                url: validated.to_string(),
                title,
                visit_count: visit_count.max(1),
                last_visited: webkit_micros_to_unix_secs(last_visit_time),
            });
        }
    }

    Ok(data)
}

fn collect_bookmarks(node: &BookmarkNode, folder: &str, out: &mut Vec<ImportedBookmark>) {
    match node.node_type.as_deref() {
        Some("url") => {
            if let Some(raw_url) = node.url.as_deref() {
                if let Ok(validated) = is_allowed_import_url(raw_url) {
                    let created_at = node
                        .date_added
                        .as_deref()
                        .and_then(|s| s.parse::<i64>().ok())
                        .map(webkit_micros_to_unix_secs)
                        .unwrap_or(0);
                    out.push(ImportedBookmark {
                        url: validated.to_string(),
                        title: node.name.clone().unwrap_or_default(),
                        folder: folder.to_string(),
                        created_at,
                    });
                }
            }
        }
        Some("folder") | None => {
            let next_folder = match node.name.as_deref().map(str::trim) {
                Some(name) if !name.is_empty() && folder.is_empty() => name.to_string(),
                Some(name) if !name.is_empty() => format!("{folder}/{name}"),
                _ => folder.to_string(),
            };
            if let Some(children) = &node.children {
                for child in children {
                    collect_bookmarks(child, &next_folder, out);
                }
            }
        }
        _ => {}
    }
}
