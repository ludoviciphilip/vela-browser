use std::path::Path;

use vela_core::url_policy::is_allowed_import_url;
use vela_storage::{ImportedBookmark, ImportedHistoryEntry};

use crate::{ImportError, ImportedProfileData, ensure_real_dir, open_sqlite_readonly_copy};

/// Converts Firefox PRTime (microseconds since 1970-01-01 UTC) to Unix seconds.
pub fn prtime_micros_to_unix_secs(prtime_micros: i64) -> i64 {
    if prtime_micros <= 0 {
        return 0;
    }
    prtime_micros / 1_000_000
}

/// Imports bookmarks and history from a Firefox profile's `places.sqlite`
/// without touching `logins.json`, `key4.db`, `cookies.sqlite`, or `cert9.db`.
pub fn import_firefox_profile(profile_dir: &Path) -> Result<ImportedProfileData, ImportError> {
    let canonical_dir = ensure_real_dir(profile_dir)?;
    let mut data = ImportedProfileData::default();

    let places_path = canonical_dir.join("places.sqlite");
    if !places_path.exists() {
        return Ok(data);
    }

    let (_tmp, conn) = open_sqlite_readonly_copy(&places_path, "places.sqlite")?;

    {
        let mut stmt = conn.prepare(
            "SELECT p.url,
                    COALESCE(b.title, p.title, ''),
                    COALESCE(parent.title, ''),
                    COALESCE(b.dateAdded, 0)
             FROM moz_bookmarks b
             JOIN moz_places p ON b.fk = p.id
             LEFT JOIN moz_bookmarks parent ON b.parent = parent.id
             WHERE b.type = 1",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        for row in rows {
            let (raw_url, title, folder, date_added) = row?;
            let Ok(validated) = is_allowed_import_url(&raw_url) else {
                continue;
            };
            data.bookmarks.push(ImportedBookmark {
                url: validated.to_string(),
                title,
                folder,
                created_at: prtime_micros_to_unix_secs(date_added),
            });
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT url,
                    COALESCE(title, ''),
                    COALESCE(visit_count, 1),
                    COALESCE(last_visit_date, 0)
             FROM moz_places
             WHERE visit_count > 0",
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
            let (raw_url, title, visit_count, last_visit_date) = row?;
            let Ok(validated) = is_allowed_import_url(&raw_url) else {
                continue;
            };
            data.history.push(ImportedHistoryEntry {
                url: validated.to_string(),
                title,
                visit_count: visit_count.max(1),
                last_visited: prtime_micros_to_unix_secs(last_visit_date),
            });
        }
    }

    Ok(data)
}
