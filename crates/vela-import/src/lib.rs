pub mod chromium;
pub mod discovery;
pub mod firefox;

use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use tempfile::TempDir;
use vela_core::ipc::DetectedBrowserProfile;
use vela_storage::{ImportedBookmark, ImportedHistoryEntry};

pub use chromium::import_chrome_profile;
pub use discovery::{BrowserSearchRoot, detect_external_profiles, detect_external_profiles_in_roots};
pub use firefox::import_firefox_profile;

pub const MAX_IMPORT_JSON_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_IMPORT_SQLITE_BYTES: u64 = 256 * 1024 * 1024;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedProfileData {
    pub bookmarks: Vec<ImportedBookmark>,
    pub history: Vec<ImportedHistoryEntry>,
}

#[derive(Debug, Clone)]
pub struct DiscoveredBrowserProfile {
    pub summary: DetectedBrowserProfile,
    pub profile_dir: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("caminho de perfil inválido ou suspeito (path traversal): {0}")]
    PathTraversal(PathBuf),
    #[error("symlink não permitido durante importação: {0}")]
    SymlinkNotAllowed(PathBuf),
    #[error("arquivo excede o tamanho máximo permitido: {0}")]
    FileTooLarge(PathBuf),
    #[error("diretório de perfil inexistente: {0}")]
    ProfileDirNotFound(PathBuf),
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("erro de JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("erro de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

pub(crate) fn ensure_real_dir(path: &Path) -> Result<PathBuf, ImportError> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == ErrorKind::NotFound {
            ImportError::ProfileDirNotFound(path.to_path_buf())
        } else {
            ImportError::Io(e)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(ImportError::SymlinkNotAllowed(path.to_path_buf()));
    }
    if !meta.is_dir() {
        return Err(ImportError::ProfileDirNotFound(path.to_path_buf()));
    }
    Ok(path.canonicalize()?)
}

pub(crate) fn ensure_real_file_within(path: &Path, max_bytes: u64) -> Result<(), ImportError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(ImportError::SymlinkNotAllowed(path.to_path_buf()));
    }
    if !meta.is_file() {
        return Err(ImportError::PathTraversal(path.to_path_buf()));
    }
    if meta.len() > max_bytes {
        return Err(ImportError::FileTooLarge(path.to_path_buf()));
    }
    Ok(())
}

pub(crate) fn resolve_contained_dir(
    canonical_root: &Path,
    candidate: &Path,
) -> Result<PathBuf, ImportError> {
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(ImportError::PathTraversal(candidate.to_path_buf()));
    }

    let meta = fs::symlink_metadata(candidate)?;
    if meta.file_type().is_symlink() {
        return Err(ImportError::SymlinkNotAllowed(candidate.to_path_buf()));
    }
    if !meta.is_dir() {
        return Err(ImportError::PathTraversal(candidate.to_path_buf()));
    }

    let canonical_target = candidate.canonicalize()?;
    if !canonical_target.starts_with(canonical_root) {
        return Err(ImportError::PathTraversal(canonical_target));
    }

    Ok(canonical_target)
}

/// Copies a SQLite database (plus optional `-wal` and `-shm` sidecars) into a
/// private `TempDir` (`0700` on Unix) and opens it strictly read-only.
pub(crate) fn open_sqlite_readonly_copy(
    src_db: &Path,
    file_name: &str,
) -> Result<(TempDir, Connection), ImportError> {
    ensure_real_file_within(src_db, MAX_IMPORT_SQLITE_BYTES)?;

    let temp_dir = TempDir::new()?;
    #[cfg(unix)]
    {
        fs::set_permissions(temp_dir.path(), fs::Permissions::from_mode(0o700))?;
    }

    let dst_db = temp_dir.path().join(file_name);
    fs::copy(src_db, &dst_db)?;

    for suffix in ["-wal", "-shm"] {
        let sidecar_src = PathBuf::from(format!("{}{}", src_db.to_string_lossy(), suffix));
        match fs::symlink_metadata(&sidecar_src) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(ImportError::SymlinkNotAllowed(sidecar_src));
                }
                if meta.is_file() && meta.len() <= MAX_IMPORT_SQLITE_BYTES {
                    let sidecar_dst =
                        PathBuf::from(format!("{}{}", dst_db.to_string_lossy(), suffix));
                    fs::copy(&sidecar_src, &sidecar_dst)?;
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(ImportError::Io(e)),
        }
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(&dst_db, flags)?;
    Ok((temp_dir, conn))
}
