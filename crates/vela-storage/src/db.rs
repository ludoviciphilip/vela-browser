use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use vela_core::ipc::{SearchItem, SearchItemKind};
use vela_core::url_policy::{is_allowed_import_url, is_allowed_navigation_url};

use crate::StorageError;
use crate::security::{enforce_file_mode_0600_if_exists, ensure_not_symlink, ensure_secure_file};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTabRecord {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedBookmark {
    pub url: String,
    pub title: String,
    pub folder: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedHistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    pub last_visited: i64,
}

pub struct ProfileDb {
    path: PathBuf,
    conn: Connection,
}

impl ProfileDb {
    pub fn open(db_path: &Path) -> Result<Self, StorageError> {
        ensure_not_symlink(db_path)?;
        ensure_secure_file(db_path)?;

        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;
            ",
        )?;

        Self::init_schema(&conn)?;
        enforce_sqlite_sidecars(db_path)?;

        Ok(Self {
            path: db_path.to_path_buf(),
            conn,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn init_schema(conn: &Connection) -> Result<(), StorageError> {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS session_tabs (
                position INTEGER NOT NULL,
                url TEXT NOT NULL,
                title TEXT NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                is_active INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY,
                url TEXT UNIQUE NOT NULL,
                title TEXT NOT NULL,
                visit_count INTEGER NOT NULL DEFAULT 1,
                last_visited INTEGER NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS history_fts USING fts5(
                title,
                url,
                content='history',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS history_ai AFTER INSERT ON history BEGIN
                INSERT INTO history_fts(rowid, title, url)
                VALUES (new.id, new.title, new.url);
            END;

            CREATE TRIGGER IF NOT EXISTS history_ad AFTER DELETE ON history BEGIN
                INSERT INTO history_fts(history_fts, rowid, title, url)
                VALUES ('delete', old.id, old.title, old.url);
            END;

            CREATE TRIGGER IF NOT EXISTS history_au AFTER UPDATE ON history BEGIN
                INSERT INTO history_fts(history_fts, rowid, title, url)
                VALUES ('delete', old.id, old.title, old.url);
                INSERT INTO history_fts(rowid, title, url)
                VALUES (new.id, new.title, new.url);
            END;

            CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY,
                url TEXT UNIQUE NOT NULL,
                title TEXT NOT NULL,
                folder TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn save_session(&mut self, tabs: &[SessionTabRecord]) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO session_tabs (position, url, title, pinned, is_active) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (pos, tab) in tabs.iter().enumerate() {
                if is_allowed_navigation_url(&tab.url).is_err() {
                    continue;
                }
                stmt.execute(params![
                    pos as i64,
                    tab.url,
                    tab.title,
                    i64::from(tab.pinned),
                    i64::from(tab.is_active),
                ])?;
            }
        }

        tx.commit()?;
        enforce_sqlite_sidecars(&self.path)?;
        Ok(())
    }

    pub fn load_session(&self) -> Result<Vec<SessionTabRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, pinned, is_active FROM session_tabs ORDER BY position ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(SessionTabRecord {
                url: row.get(0)?,
                title: row.get(1)?,
                pinned: row.get::<_, i64>(2)? != 0,
                is_active: row.get::<_, i64>(3)? != 0,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            let rec = row?;
            if is_allowed_navigation_url(&rec.url).is_ok() {
                out.push(rec);
            }
        }
        Ok(out)
    }

    pub fn record_visit(&mut self, url: &str, title: &str) -> Result<(), StorageError> {
        let Ok(validated) = is_allowed_import_url(url) else {
            return Ok(());
        };
        let normalized = validated.to_string();
        let now = Utc::now().timestamp();

        self.conn.execute(
            "
            INSERT INTO history (url, title, visit_count, last_visited)
            VALUES (?1, ?2, 1, ?3)
            ON CONFLICT(url) DO UPDATE SET
                title = CASE WHEN excluded.title != '' THEN excluded.title ELSE history.title END,
                visit_count = history.visit_count + 1,
                last_visited = excluded.last_visited
            ",
            params![normalized, title.trim(), now],
        )?;
        enforce_sqlite_sidecars(&self.path)?;
        Ok(())
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) -> Result<bool, StorageError> {
        let validated = is_allowed_navigation_url(url)?;
        let normalized = validated.to_string();

        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM bookmarks WHERE url = ?1",
                params![&normalized],
                |r| r.get(0),
            )
            .optional()?;

        if let Some(id) = existing {
            self.conn
                .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
            enforce_sqlite_sidecars(&self.path)?;
            Ok(false)
        } else {
            let now = Utc::now().timestamp();
            let final_title = if title.trim().is_empty() {
                normalized.clone()
            } else {
                title.trim().to_string()
            };
            self.conn.execute(
                "INSERT INTO bookmarks (url, title, folder, created_at) VALUES (?1, ?2, '', ?3)",
                params![normalized, final_title, now],
            )?;
            enforce_sqlite_sidecars(&self.path)?;
            Ok(true)
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool, StorageError> {
        let Ok(validated) = is_allowed_navigation_url(url) else {
            return Ok(false);
        };
        let normalized = validated.to_string();
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM bookmarks WHERE url = ?1 LIMIT 1",
                params![normalized],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn all_bookmarked_urls(&self) -> Result<HashSet<String>, StorageError> {
        let mut stmt = self.conn.prepare("SELECT url FROM bookmarks")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        Ok(set)
    }

    /// Searches bookmarks and FTS5 history, returning up to `limit` deduplicated items.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchItem>, StorageError> {
        if limit == 0 {
            return Ok(Vec::new());
        }

        let trimmed = query.trim();
        let mut results = Vec::new();
        let mut seen_urls = HashSet::new();

        if trimmed.is_empty() {
            let mut b_stmt = self.conn.prepare(
                "SELECT title, url FROM bookmarks ORDER BY created_at DESC LIMIT ?1",
            )?;
            let b_rows = b_stmt.query_map(params![limit as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in b_rows {
                let (title, url) = row?;
                if seen_urls.insert(url.clone()) {
                    results.push(SearchItem {
                        kind: SearchItemKind::Bookmark,
                        title,
                        url,
                        tab_id: None,
                        lifecycle: None,
                        pinned: false,
                    });
                }
            }

            if results.len() < limit {
                let remaining = (limit - results.len()) as i64;
                let mut h_stmt = self.conn.prepare(
                    "SELECT title, url FROM history ORDER BY last_visited DESC, visit_count DESC LIMIT ?1",
                )?;
                let h_rows = h_stmt.query_map(params![remaining], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?;
                for row in h_rows {
                    let (title, url) = row?;
                    if seen_urls.insert(url.clone()) {
                        results.push(SearchItem {
                            kind: SearchItemKind::History,
                            title,
                            url,
                            tab_id: None,
                            lifecycle: None,
                            pinned: false,
                        });
                    }
                }
            }
            return Ok(results);
        }

        let like_pattern = format!("%{}%", escape_like(trimmed));
        let mut b_stmt = self.conn.prepare(
            "SELECT title, url FROM bookmarks
             WHERE title LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\'
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        let b_rows = b_stmt.query_map(params![like_pattern, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in b_rows {
            let (title, url) = row?;
            if seen_urls.insert(url.clone()) {
                results.push(SearchItem {
                    kind: SearchItemKind::Bookmark,
                    title,
                    url,
                    tab_id: None,
                    lifecycle: None,
                    pinned: false,
                });
            }
        }

        if results.len() < limit {
            if let Some(fts_query) = build_safe_fts5_query(trimmed) {
                let mut h_stmt = self.conn.prepare(
                    "SELECT h.title, h.url
                     FROM history_fts f
                     JOIN history h ON h.id = f.rowid
                     WHERE history_fts MATCH ?1
                     ORDER BY bm25(history_fts), h.visit_count DESC, h.last_visited DESC
                     LIMIT ?2",
                )?;
                let h_rows = h_stmt.query_map(params![fts_query, limit as i64], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?;
                for row in h_rows {
                    if results.len() >= limit {
                        break;
                    }
                    let (title, url) = row?;
                    if seen_urls.insert(url.clone()) {
                        results.push(SearchItem {
                            kind: SearchItemKind::History,
                            title,
                            url,
                            tab_id: None,
                            lifecycle: None,
                            pinned: false,
                        });
                    }
                }
            }
        }

        Ok(results)
    }

    /// Bulk imports bookmarks and history entries in a single transaction,
    /// filtering every URL through `vela_core::url_policy::is_allowed_import_url`.
    pub fn bulk_import(
        &mut self,
        bookmarks: &[ImportedBookmark],
        history: &[ImportedHistoryEntry],
    ) -> Result<(usize, usize), StorageError> {
        let tx = self.conn.transaction()?;
        let mut bookmarks_inserted = 0usize;
        let mut history_inserted = 0usize;

        {
            let mut b_stmt = tx.prepare(
                "INSERT INTO bookmarks (url, title, folder, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(url) DO NOTHING",
            )?;
            for b in bookmarks {
                let Ok(url) = is_allowed_import_url(&b.url) else {
                    continue;
                };
                let normalized = url.to_string();
                let title = if b.title.trim().is_empty() {
                    normalized.as_str()
                } else {
                    b.title.trim()
                };
                let changed = b_stmt.execute(params![
                    normalized,
                    title,
                    b.folder.trim(),
                    b.created_at.max(0),
                ])?;
                bookmarks_inserted += changed;
            }
        }

        {
            let mut h_stmt = tx.prepare(
                "INSERT INTO history (url, title, visit_count, last_visited)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(url) DO UPDATE SET
                     title = CASE WHEN history.title = '' THEN excluded.title ELSE history.title END,
                     visit_count = MAX(history.visit_count, excluded.visit_count),
                     last_visited = MAX(history.last_visited, excluded.last_visited)",
            )?;
            for h in history {
                let Ok(url) = is_allowed_import_url(&h.url) else {
                    continue;
                };
                let normalized = url.to_string();
                let changed = h_stmt.execute(params![
                    normalized,
                    h.title.trim(),
                    h.visit_count.max(1),
                    h.last_visited.max(0),
                ])?;
                history_inserted += changed;
            }
        }

        tx.commit()?;
        enforce_sqlite_sidecars(&self.path)?;
        Ok((bookmarks_inserted, history_inserted))
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        enforce_sqlite_sidecars(&self.path)?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val)
    }
}

fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn build_safe_fts5_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|token| {
            let escaped = token.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn enforce_sqlite_sidecars(db_path: &Path) -> Result<(), StorageError> {
    enforce_file_mode_0600_if_exists(db_path)?;
    let s = db_path.to_string_lossy();
    enforce_file_mode_0600_if_exists(Path::new(&format!("{s}-wal")))?;
    enforce_file_mode_0600_if_exists(Path::new(&format!("{s}-shm")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProfileRegistry, validate_profile_id};
    use tempfile::TempDir;
    use vela_core::ipc::{ProfileId, ProfileSettings, ThemeKind};

    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn validates_profile_ids_and_rejects_traversal() {
        assert!(validate_profile_id(&ProfileId("default".into())).is_ok());
        assert!(validate_profile_id(&ProfileId("work_2026-dev".into())).is_ok());

        for bad in ["", ".", "..", "../etc", "a/b", "a\\b", "a\0b", "has space"] {
            assert!(
                validate_profile_id(&ProfileId(bad.into())).is_err(),
                "expected `{bad}` to fail"
            );
        }
        let too_long = "a".repeat(65);
        assert!(validate_profile_id(&ProfileId(too_long)).is_err());
    }

    #[test]
    fn registry_lifecycle_and_permissions() {
        let tmp = TempDir::new().unwrap();
        let mut reg = ProfileRegistry::open_at(tmp.path().to_path_buf()).unwrap();

        assert_eq!(reg.active_profile_id().0, "default");
        assert_eq!(reg.list_profiles().len(), 1);

        // Cannot delete the last remaining profile
        assert!(matches!(
            reg.delete_profile(&ProfileId("default".into())),
            Err(StorageError::CannotDeleteLastProfile)
        ));

        let work = reg
            .create_profile("Trabalho".into(), "#10b981".into(), ThemeKind::Nord)
            .unwrap();
        assert_eq!(work.id.0, "trabalho");
        assert_eq!(reg.list_profiles().len(), 2);

        reg.switch_profile(&work.id).unwrap();
        assert_eq!(reg.active_profile_id(), &work.id);

        let updated = ProfileSettings {
            idle_timeout_secs: 120,
            max_warm_tabs: 2,
            ..work.settings.clone()
        };
        reg.update_profile_settings(&work.id, updated.clone()).unwrap();
        assert_eq!(reg.active_profile().settings.idle_timeout_secs, 120);

        #[cfg(unix)]
        {
            let dir_mode = std::fs::metadata(reg.profile_dir(&work.id).unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);

            let manifest_mode = std::fs::metadata(tmp.path().join("profiles.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(manifest_mode, 0o600);
        }

        let fallback = reg.delete_profile(&work.id).unwrap();
        assert_eq!(fallback.0, "default");
        assert_eq!(reg.list_profiles().len(), 1);
    }

    #[test]
    fn db_session_history_fts_bookmarks_and_bulk_import() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("vela.db");
        let mut db = ProfileDb::open(&db_path).unwrap();

        #[cfg(unix)]
        {
            let db_mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(db_mode, 0o600);
        }

        db.save_session(&[
            SessionTabRecord {
                url: "https://rust-lang.org/".into(),
                title: "Rust".into(),
                pinned: true,
                is_active: false,
            },
            SessionTabRecord {
                url: "https://docs.rs/".into(),
                title: "Docs.rs".into(),
                pinned: false,
                is_active: true,
            },
            SessionTabRecord {
                url: "javascript:alert(1)".into(),
                title: "Evil".into(),
                pinned: false,
                is_active: false,
            },
        ])
        .unwrap();

        let loaded = db.load_session().unwrap();
        assert_eq!(loaded.len(), 2);
        assert!(loaded[0].pinned);
        assert!(loaded[1].is_active);

        db.record_visit("https://rust-lang.org", "Rust Programming Language")
            .unwrap();
        db.record_visit("https://rust-lang.org", "Rust Programming Language")
            .unwrap();

        assert!(db.toggle_bookmark("https://docs.rs", "Docs.rs").unwrap());
        assert!(db.is_bookmarked("https://docs.rs").unwrap());

        let results = db.search("rust", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].kind, SearchItemKind::History);
        assert_eq!(results[0].url, "https://rust-lang.org/");

        // Safe FTS5 query with special punctuation must not error
        assert!(db.search("rust: \"async\" (test)*", 10).is_ok());

        let (b_count, h_count) = db
            .bulk_import(
                &[
                    ImportedBookmark {
                        url: "https://example.com".into(),
                        title: "Example".into(),
                        folder: "Imported".into(),
                        created_at: 1700000000,
                    },
                    ImportedBookmark {
                        url: "javascript:alert(1)".into(),
                        title: "Blocked".into(),
                        folder: "".into(),
                        created_at: 1700000000,
                    },
                ],
                &[
                    ImportedHistoryEntry {
                        url: "https://crates.io".into(),
                        title: "crates.io".into(),
                        visit_count: 5,
                        last_visited: 1700000100,
                    },
                    ImportedHistoryEntry {
                        url: "file:///etc/passwd".into(),
                        title: "Blocked".into(),
                        visit_count: 1,
                        last_visited: 1700000100,
                    },
                ],
            )
            .unwrap();

        assert_eq!(b_count, 1);
        assert_eq!(h_count, 1);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_db_and_dir() {
        let tmp = TempDir::new().unwrap();
        let target = tmp.path().join("real.db");
        std::fs::write(&target, b"").unwrap();
        let link = tmp.path().join("link.db");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        assert!(matches!(
            ProfileDb::open(&link),
            Err(StorageError::SymlinkDetected(_))
        ));
    }
}
