pub mod db;
pub mod registry;
pub mod security;

use std::path::PathBuf;

pub use db::{ImportedBookmark, ImportedHistoryEntry, ProfileDb, SessionTabRecord};
pub use registry::{ProfileRecord, ProfileRegistry};
pub use security::{
    atomic_write_secure, ensure_not_symlink, ensure_secure_dir, ensure_secure_file,
    validate_profile_id,
};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("ID de perfil inválido: {0}")]
    InvalidProfileId(String),
    #[error("nome de perfil inválido: {0}")]
    InvalidProfileName(String),
    #[error("cor de destaque inválida: {0}")]
    InvalidAccentColor(String),
    #[error("perfil não encontrado: {0}")]
    ProfileNotFound(String),
    #[error("não é possível excluir o último perfil restante")]
    CannotDeleteLastProfile,
    #[error("symlink detectado em caminho protegido: {0}")]
    SymlinkDetected(PathBuf),
    #[error("caminho inválido ou não é diretório: {0}")]
    InvalidPath(PathBuf),
    #[error("diretório de dados da aplicação indisponível")]
    NoDataDir,
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("erro de JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("erro de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("URL inválida: {0}")]
    UrlPolicy(#[from] vela_core::url_policy::UrlPolicyError),
}
