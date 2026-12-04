use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

use vela_core::ipc::{MAX_PROFILE_ID_BYTES, ProfileId};

use crate::StorageError;

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

/// Validates `ProfileId` against `^[a-zA-Z0-9_-]{1,64}$`.
pub fn validate_profile_id(id: &ProfileId) -> Result<(), StorageError> {
    let raw = id.0.as_str();
    if raw.is_empty() || raw.len() > MAX_PROFILE_ID_BYTES {
        return Err(StorageError::InvalidProfileId(raw.to_string()));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(StorageError::InvalidProfileId(raw.to_string()));
    }
    Ok(())
}

/// Verifies that `path` is not a symlink (if it exists).
pub fn ensure_not_symlink(path: &Path) -> Result<(), StorageError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                Err(StorageError::SymlinkDetected(path.to_path_buf()))
            } else {
                Ok(())
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Ensures `path` exists as a real (non-symlink) directory with mode `0700` on Unix.
pub fn ensure_secure_dir(path: &Path) -> Result<(), StorageError> {
    ensure_not_symlink(path)?;

    if !path.exists() {
        #[cfg(unix)]
        {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path)?;
        }
        #[cfg(not(unix))]
        {
            fs::create_dir_all(path)?;
        }
    }

    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(StorageError::SymlinkDetected(path.to_path_buf()));
    }
    if !meta.is_dir() {
        return Err(StorageError::InvalidPath(path.to_path_buf()));
    }

    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }

    Ok(())
}

/// Ensures `path` exists as a regular (non-symlink) file with mode `0600` on Unix.
pub fn ensure_secure_file(path: &Path) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        ensure_secure_dir(parent)?;
    }
    ensure_not_symlink(path)?;

    if !path.exists() {
        #[cfg(unix)]
        {
            OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .mode(0o600)
                .open(path)?;
        }
        #[cfg(not(unix))]
        {
            OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(path)?;
        }
    }

    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(StorageError::SymlinkDetected(path.to_path_buf()));
    }
    if !meta.is_file() {
        return Err(StorageError::InvalidPath(path.to_path_buf()));
    }

    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }

    Ok(())
}

/// Atomically writes `bytes` to `path` with `0600` permissions on Unix.
pub fn atomic_write_secure(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        ensure_secure_dir(parent)?;
    }
    ensure_not_symlink(path)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{}", std::process::id()));
    ensure_not_symlink(&tmp_path)?;

    #[cfg(unix)]
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&tmp_path)?;

    #[cfg(not(unix))]
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&tmp_path)?;

    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);

    #[cfg(unix)]
    {
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
    }

    fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn enforce_file_mode_0600_if_exists(path: &Path) -> Result<(), StorageError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(StorageError::SymlinkDetected(path.to_path_buf()));
            }
            #[cfg(unix)]
            {
                fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
            }
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
