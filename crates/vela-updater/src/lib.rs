use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use url::Url;

pub const GITHUB_OWNER: &str = "ludoviciphilip";
pub const GITHUB_REPO: &str = "vela-browser";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MAX_ARCHIVE_BYTES: usize = 150 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: usize = 256 * 1024;
const HTTP_TIMEOUT_SECS: u64 = 15;

const ALLOWED_GITHUB_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseUpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub release_notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub checksum_url: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdaterError {
    #[error("erro de requisição HTTP: {0}")]
    Http(String),
    #[error("resposta JSON inválida do GitHub: {0}")]
    InvalidResponse(String),
    #[error("versão semver inválida: {0}")]
    InvalidVersion(String),
    #[error("URL de download não permitida: {0}")]
    DisallowedUrl(String),
    #[error("asset da plataforma não encontrado na release: {0}")]
    AssetNotFound(String),
    #[error("arquivo de checksum SHA-256 não encontrado na release")]
    ChecksumNotFound,
    #[error("falha na verificação SHA-256: esperado {expected}, obtido {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("arquivo baixado excede o limite de {MAX_ARCHIVE_BYTES} bytes")]
    PayloadTooLarge,
    #[error("entrada insegura no pacote de atualização: {0}")]
    UnsafeArchiveEntry(String),
    #[error("binário '{0}' não encontrado dentro do pacote")]
    BinaryNotFoundInArchive(String),
    #[error("erro de I/O: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn expected_asset_name() -> Option<&'static str> {
    expected_asset_name_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn expected_asset_name_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("vela-linux-x86_64.tar.gz"),
        ("macos", "aarch64") => Some("vela-macos-aarch64.tar.gz"),
        ("macos", "x86_64") => Some("vela-macos-x86_64.tar.gz"),
        ("windows", "x86_64") => Some("vela-windows-x86_64.zip"),
        _ => None,
    }
}

pub fn expected_binary_name() -> &'static str {
    if cfg!(windows) {
        "vela.exe"
    } else {
        "vela"
    }
}

pub fn validate_github_download_url(raw: &str) -> Result<Url, UpdaterError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| UpdaterError::DisallowedUrl(raw.to_string()))?;
    if parsed.scheme() != "https" {
        return Err(UpdaterError::DisallowedUrl(raw.to_string()));
    }
    let Some(host) = parsed.host_str() else {
        return Err(UpdaterError::DisallowedUrl(raw.to_string()));
    };
    let host_lower = host.to_ascii_lowercase();
    if !ALLOWED_GITHUB_HOSTS.contains(&host_lower.as_str()) {
        return Err(UpdaterError::DisallowedUrl(raw.to_string()));
    }
    Ok(parsed)
}

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .user_agent(&format!("vela-browser/{CURRENT_VERSION}"))
        .build()
}

pub fn check_for_updates(current_version: &str) -> Result<Option<ReleaseUpdateInfo>, UpdaterError> {
    let api_url = format!(
        "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest"
    );
    validate_github_download_url(&api_url)?;

    let agent = build_agent();
    let resp = agent
        .get(&api_url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => {
                UpdaterError::InvalidResponse("Nenhuma release publicada encontrada ainda".into())
            }
            other => UpdaterError::Http(other.to_string()),
        })?;

    let release: GithubRelease = resp
        .into_json()
        .map_err(|e| UpdaterError::InvalidResponse(e.to_string()))?;

    if release.draft || release.prerelease {
        return Ok(None);
    }

    let remote_ver_str = release.tag_name.trim().trim_start_matches('v');
    let remote_ver = semver::Version::parse(remote_ver_str)
        .map_err(|_| UpdaterError::InvalidVersion(release.tag_name.clone()))?;
    let local_ver = semver::Version::parse(current_version.trim().trim_start_matches('v'))
        .map_err(|_| UpdaterError::InvalidVersion(current_version.to_string()))?;

    if remote_ver <= local_ver {
        return Ok(None);
    }

    let asset_name = expected_asset_name()
        .ok_or_else(|| {
            UpdaterError::AssetNotFound(format!(
                "{}-{}",
                std::env::consts::OS,
                std::env::consts::ARCH
            ))
        })?
        .to_string();

    let asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| UpdaterError::AssetNotFound(asset_name.clone()))?;

    let per_asset_sha = format!("{asset_name}.sha256");
    let checksum_asset = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt" || a.name == per_asset_sha)
        .ok_or(UpdaterError::ChecksumNotFound)?;

    validate_github_download_url(&asset.browser_download_url)?;
    validate_github_download_url(&checksum_asset.browser_download_url)?;

    Ok(Some(ReleaseUpdateInfo {
        version: remote_ver.to_string(),
        tag_name: release.tag_name,
        release_notes: release.body.unwrap_or_default(),
        asset_name,
        asset_url: asset.browser_download_url.clone(),
        checksum_url: checksum_asset.browser_download_url.clone(),
    }))
}

pub fn parse_sha256_for_asset(sums_content: &str, asset_name: &str) -> Option<String> {
    for raw_line in sums_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        match parts.next() {
            Some(file_part) => {
                let cleaned = file_part.trim_start_matches('*');
                let file_name = Path::new(cleaned)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(cleaned);
                if file_name == asset_name {
                    return Some(hash.to_ascii_lowercase());
                }
            }
            None => {
                // Suporta arquivo `<asset>.sha256` contendo apenas o hash
                return Some(hash.to_ascii_lowercase());
            }
        }
    }
    None
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), UpdaterError> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(UpdaterError::ChecksumMismatch { expected, actual });
    }
    Ok(())
}

fn download_bytes_bounded(agent: &ureq::Agent, url_str: &str, max_bytes: usize) -> Result<Vec<u8>, UpdaterError> {
    validate_github_download_url(url_str)?;
    let resp = agent
        .get(url_str)
        .call()
        .map_err(|e| UpdaterError::Http(e.to_string()))?;
    validate_github_download_url(resp.get_url())?;

    if let Some(len_str) = resp.header("Content-Length") {
        if let Ok(len) = len_str.parse::<usize>() {
            if len > max_bytes {
                return Err(UpdaterError::PayloadTooLarge);
            }
        }
    }

    let mut buf = Vec::new();
    let mut reader = resp.into_reader().take((max_bytes + 1) as u64);
    reader.read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(UpdaterError::PayloadTooLarge);
    }
    Ok(buf)
}

fn validate_archive_entry_path(entry_path: &Path) -> Result<Option<&str>, UpdaterError> {
    if entry_path.is_absolute() {
        return Err(UpdaterError::UnsafeArchiveEntry(
            entry_path.display().to_string(),
        ));
    }
    for comp in entry_path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(UpdaterError::UnsafeArchiveEntry(
                    entry_path.display().to_string(),
                ));
            }
            Component::Normal(_) | Component::CurDir => {}
        }
    }
    Ok(entry_path.file_name().and_then(|s| s.to_str()))
}

fn extract_binary_from_tar_gz(
    archive_bytes: &[u8],
    binary_name: &str,
    dest_path: &Path,
) -> Result<(), UpdaterError> {
    let decoder = flate2::read::GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = tar::Archive::new(decoder);
    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        let path = entry.path()?.into_owned();
        let file_name = validate_archive_entry_path(&path)?;
        if entry.header().entry_type().is_file() && file_name == Some(binary_name) {
            let mut out = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(dest_path)?;
            io::copy(&mut entry, &mut out)?;
            out.flush()?;
            return Ok(());
        }
    }
    Err(UpdaterError::BinaryNotFoundInArchive(
        binary_name.to_string(),
    ))
}

fn extract_binary_from_zip(
    archive_bytes: &[u8],
    binary_name: &str,
    dest_path: &Path,
) -> Result<(), UpdaterError> {
    let reader = Cursor::new(archive_bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| UpdaterError::InvalidResponse(e.to_string()))?;
    for idx in 0..archive.len() {
        let mut file = archive
            .by_index(idx)
            .map_err(|e| UpdaterError::InvalidResponse(e.to_string()))?;
        let Some(enclosed) = file.enclosed_name() else {
            return Err(UpdaterError::UnsafeArchiveEntry(file.name().to_string()));
        };
        let file_name = validate_archive_entry_path(&enclosed)?;
        if file.is_file() && file_name == Some(binary_name) {
            let mut out = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(dest_path)?;
            io::copy(&mut file, &mut out)?;
            out.flush()?;
            return Ok(());
        }
    }
    Err(UpdaterError::BinaryNotFoundInArchive(
        binary_name.to_string(),
    ))
}

fn create_secure_temp_dir() -> Result<TempDir, UpdaterError> {
    let dir = TempDir::new()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

fn old_binary_path_for(exe_path: &Path) -> PathBuf {
    let file_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("vela");
    exe_path.with_file_name(format!("{file_name}.old"))
}

pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_binary_path_for(&exe);
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
    }
}

pub fn download_and_install_update(info: &ReleaseUpdateInfo) -> Result<String, UpdaterError> {
    let agent = build_agent();

    let sums_bytes = download_bytes_bounded(&agent, &info.checksum_url, MAX_CHECKSUM_BYTES)?;
    let sums_str = String::from_utf8(sums_bytes)
        .map_err(|_| UpdaterError::InvalidResponse("SHA256SUMS inválido (não UTF-8)".into()))?;
    let expected_sha = parse_sha256_for_asset(&sums_str, &info.asset_name)
        .ok_or(UpdaterError::ChecksumNotFound)?;

    let archive_bytes = download_bytes_bounded(&agent, &info.asset_url, MAX_ARCHIVE_BYTES)?;
    verify_sha256(&archive_bytes, &expected_sha)?;

    let temp_dir = create_secure_temp_dir()?;
    let binary_name = expected_binary_name();
    let extracted_bin = temp_dir.path().join(binary_name);

    if info.asset_name.ends_with(".tar.gz") {
        extract_binary_from_tar_gz(&archive_bytes, binary_name, &extracted_bin)?;
    } else if info.asset_name.ends_with(".zip") {
        extract_binary_from_zip(&archive_bytes, binary_name, &extracted_bin)?;
    } else {
        return Err(UpdaterError::AssetNotFound(info.asset_name.clone()));
    }

    let current_exe = std::env::current_exe()?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| io::Error::other("diretório do executável indisponível"))?;
    let staged_new = exe_dir.join(format!(".{binary_name}.new.{}", std::process::id()));
    let old_exe = old_binary_path_for(&current_exe);

    {
        let mut src = File::open(&extracted_bin)?;
        let mut dst = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&staged_new)?;
        io::copy(&mut src, &mut dst)?;
        dst.flush()?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged_new, fs::Permissions::from_mode(0o755))?;
    }

    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }
    if let Err(err) = fs::rename(&current_exe, &old_exe) {
        let _ = fs::remove_file(&staged_new);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&staged_new, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        let _ = fs::remove_file(&staged_new);
        return Err(err.into());
    }

    Ok(info.version.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    #[test]
    fn maps_platform_asset_names() {
        assert_eq!(
            expected_asset_name_for("linux", "x86_64"),
            Some("vela-linux-x86_64.tar.gz")
        );
        assert_eq!(
            expected_asset_name_for("macos", "aarch64"),
            Some("vela-macos-aarch64.tar.gz")
        );
        assert_eq!(
            expected_asset_name_for("macos", "x86_64"),
            Some("vela-macos-x86_64.tar.gz")
        );
        assert_eq!(
            expected_asset_name_for("windows", "x86_64"),
            Some("vela-windows-x86_64.zip")
        );
    }

    #[test]
    fn validates_only_https_github_urls() {
        assert!(validate_github_download_url(
            "https://api.github.com/repos/ludoviciphilip/vela-browser/releases/latest"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://github.com/ludoviciphilip/vela-browser/releases/download/v0.2.0/vela-linux-x86_64.tar.gz"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        )
        .is_ok());

        assert!(validate_github_download_url(
            "http://github.com/ludoviciphilip/vela-browser/releases/latest"
        )
        .is_err());
        assert!(validate_github_download_url("https://evil.example.com/vela.tar.gz").is_err());
    }

    #[test]
    fn parses_and_verifies_sha256_checksums() {
        let payload = b"vela-binary-content";
        let mut hasher = Sha256::new();
        hasher.update(payload);
        let digest = hex::encode(hasher.finalize());

        let sums = format!(
            "0000000000000000000000000000000000000000000000000000000000000000  other.zip\n{digest}  vela-linux-x86_64.tar.gz\n"
        );
        let parsed = parse_sha256_for_asset(&sums, "vela-linux-x86_64.tar.gz").unwrap();
        assert_eq!(parsed, digest);
        assert!(verify_sha256(payload, &parsed).is_ok());
        assert!(verify_sha256(b"tampered", &parsed).is_err());
    }

    #[test]
    fn rejects_tar_path_traversal() {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            let data = b"evil";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            // `append_data` rejeita `..` por padrão no crate `tar`, então testamos
            // diretamente a função de validação além de um pacote válido.
            builder
                .append_data(&mut header, "bin/vela", &data[..])
                .unwrap();
        }
        let valid_tgz = encoder.finish().unwrap();

        let dir = TempDir::new().unwrap();
        let dest = dir.path().join("vela");
        assert!(extract_binary_from_tar_gz(&valid_tgz, "vela", &dest).is_ok());
        assert_eq!(fs::read(&dest).unwrap(), b"evil");

        assert!(validate_archive_entry_path(Path::new("../evil")).is_err());
        assert!(validate_archive_entry_path(Path::new("/usr/bin/vela")).is_err());
    }
}
