use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use vela_core::ipc::{
    MAX_NAME_BYTES, MAX_PROFILE_ID_BYTES, ProfileId, ProfileSettings, ProfileSummary, ThemeKind,
};

use crate::StorageError;
use crate::security::{
    atomic_write_secure, ensure_not_symlink, ensure_secure_dir, validate_profile_id,
};

const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_PROFILE_ID: &str = "default";
const DEFAULT_PROFILE_NAME: &str = "Padrão";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRecord {
    pub id: ProfileId,
    pub name: String,
    pub settings: ProfileSettings,
}

impl ProfileRecord {
    pub fn to_summary(&self, is_active: bool) -> ProfileSummary {
        ProfileSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            accent_color: self.settings.accent_color.clone(),
            theme: self.settings.theme,
            is_active,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProfilesManifest {
    active_profile_id: ProfileId,
    profiles: Vec<ProfileRecord>,
}

#[derive(Debug, Clone)]
pub struct ProfileRegistry {
    base_dir: PathBuf,
    manifest: ProfilesManifest,
}

impl ProfileRegistry {
    pub fn open_default() -> Result<Self, StorageError> {
        let proj = ProjectDirs::from("dev", "vela", "Vela").ok_or(StorageError::NoDataDir)?;
        Self::open_at(proj.data_local_dir().to_path_buf())
    }

    pub fn open_at(base_dir: PathBuf) -> Result<Self, StorageError> {
        ensure_secure_dir(&base_dir)?;
        ensure_secure_dir(&base_dir.join("profiles"))?;

        let manifest_path = base_dir.join("profiles.json");
        ensure_not_symlink(&manifest_path)?;

        let mut manifest = if manifest_path.exists() {
            let meta = fs::symlink_metadata(&manifest_path)?;
            if meta.file_type().is_symlink() {
                return Err(StorageError::SymlinkDetected(manifest_path));
            }
            if meta.len() > MAX_MANIFEST_BYTES {
                return Err(StorageError::InvalidPath(manifest_path));
            }
            let raw = fs::read_to_string(&manifest_path)?;
            let parsed: ProfilesManifest = serde_json::from_str(&raw)?;
            for p in &parsed.profiles {
                validate_profile_id(&p.id)?;
            }
            validate_profile_id(&parsed.active_profile_id)?;
            parsed
        } else {
            ProfilesManifest {
                active_profile_id: ProfileId(DEFAULT_PROFILE_ID.to_string()),
                profiles: vec![ProfileRecord {
                    id: ProfileId(DEFAULT_PROFILE_ID.to_string()),
                    name: DEFAULT_PROFILE_NAME.to_string(),
                    settings: ProfileSettings::default(),
                }],
            }
        };

        if manifest.profiles.is_empty() {
            manifest.profiles.push(ProfileRecord {
                id: ProfileId(DEFAULT_PROFILE_ID.to_string()),
                name: DEFAULT_PROFILE_NAME.to_string(),
                settings: ProfileSettings::default(),
            });
        }

        if !manifest
            .profiles
            .iter()
            .any(|p| p.id == manifest.active_profile_id)
        {
            manifest.active_profile_id = manifest.profiles[0].id.clone();
        }

        let reg = Self { base_dir, manifest };
        for p in &reg.manifest.profiles {
            let _ = reg.profile_webview_dir(&p.id)?;
        }
        reg.save()?;
        Ok(reg)
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    fn save(&self) -> Result<(), StorageError> {
        let json = serde_json::to_vec_pretty(&self.manifest)?;
        atomic_write_secure(&self.base_dir.join("profiles.json"), &json)
    }

    pub fn list_profiles(&self) -> Vec<ProfileSummary> {
        self.manifest
            .profiles
            .iter()
            .map(|p| p.to_summary(p.id == self.manifest.active_profile_id))
            .collect()
    }

    pub fn active_profile_id(&self) -> &ProfileId {
        &self.manifest.active_profile_id
    }

    pub fn active_profile(&self) -> &ProfileRecord {
        self.manifest
            .profiles
            .iter()
            .find(|p| p.id == self.manifest.active_profile_id)
            .unwrap_or(&self.manifest.profiles[0])
    }

    pub fn get_profile(&self, id: &ProfileId) -> Option<&ProfileRecord> {
        self.manifest.profiles.iter().find(|p| &p.id == id)
    }

    pub fn profile_dir(&self, id: &ProfileId) -> Result<PathBuf, StorageError> {
        validate_profile_id(id)?;
        let profiles_root = self.base_dir.join("profiles");
        ensure_secure_dir(&profiles_root)?;
        let dir = profiles_root.join(&id.0);
        ensure_secure_dir(&dir)?;
        Ok(dir)
    }

    pub fn profile_webview_dir(&self, id: &ProfileId) -> Result<PathBuf, StorageError> {
        let dir = self.profile_dir(id)?.join("webview");
        ensure_secure_dir(&dir)?;
        Ok(dir)
    }

    pub fn profile_db_path(&self, id: &ProfileId) -> Result<PathBuf, StorageError> {
        Ok(self.profile_dir(id)?.join("vela.db"))
    }

    pub fn create_profile(
        &mut self,
        name: String,
        accent_color: String,
        theme: ThemeKind,
    ) -> Result<ProfileRecord, StorageError> {
        let clean_name = name.trim().to_string();
        if clean_name.is_empty()
            || clean_name.len() > MAX_NAME_BYTES
            || clean_name.chars().any(|c| c.is_control())
        {
            return Err(StorageError::InvalidProfileName(name));
        }

        let clean_accent = validate_accent_color(&accent_color)?;
        let id = self.allocate_unique_id(&clean_name);
        validate_profile_id(&id)?;

        let settings = ProfileSettings {
            theme,
            accent_color: clean_accent,
            ..ProfileSettings::default()
        };

        let record = ProfileRecord {
            id: id.clone(),
            name: clean_name,
            settings,
        };

        let _ = self.profile_webview_dir(&id)?;
        self.manifest.profiles.push(record.clone());
        self.save()?;
        Ok(record)
    }

    pub fn delete_profile(&mut self, id: &ProfileId) -> Result<ProfileId, StorageError> {
        validate_profile_id(id)?;
        if self.manifest.profiles.len() <= 1 {
            return Err(StorageError::CannotDeleteLastProfile);
        }

        let pos = self
            .manifest
            .profiles
            .iter()
            .position(|p| &p.id == id)
            .ok_or_else(|| StorageError::ProfileNotFound(id.0.clone()))?;

        self.manifest.profiles.remove(pos);

        if &self.manifest.active_profile_id == id {
            self.manifest.active_profile_id = self.manifest.profiles[0].id.clone();
        }

        self.save()?;

        let dir = self.base_dir.join("profiles").join(&id.0);
        if dir.exists() {
            ensure_not_symlink(&dir)?;
            fs::remove_dir_all(&dir)?;
        }

        Ok(self.manifest.active_profile_id.clone())
    }

    pub fn switch_profile(&mut self, id: &ProfileId) -> Result<&ProfileRecord, StorageError> {
        validate_profile_id(id)?;
        if !self.manifest.profiles.iter().any(|p| &p.id == id) {
            return Err(StorageError::ProfileNotFound(id.0.clone()));
        }
        let _ = self.profile_webview_dir(id)?;
        self.manifest.active_profile_id = id.clone();
        self.save()?;
        Ok(self.active_profile())
    }

    pub fn update_profile_settings(
        &mut self,
        id: &ProfileId,
        mut settings: ProfileSettings,
    ) -> Result<(), StorageError> {
        validate_profile_id(id)?;
        settings.accent_color = validate_accent_color(&settings.accent_color)?;
        settings.max_warm_tabs = settings.max_warm_tabs.min(64);
        settings.idle_timeout_secs = settings.idle_timeout_secs.clamp(10, 86_400);

        let record = self
            .manifest
            .profiles
            .iter_mut()
            .find(|p| &p.id == id)
            .ok_or_else(|| StorageError::ProfileNotFound(id.0.clone()))?;

        record.settings = settings;
        self.save()?;
        Ok(())
    }

    fn allocate_unique_id(&self, name: &str) -> ProfileId {
        let mut slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();

        while slug.contains("--") {
            slug = slug.replace("--", "-");
        }
        slug = slug.trim_matches('-').to_string();
        if slug.is_empty() {
            slug = "profile".to_string();
        }
        if slug.len() > 48 {
            slug.truncate(48);
        }

        if !self.manifest.profiles.iter().any(|p| p.id.0 == slug) {
            return ProfileId(slug);
        }

        let mut counter = 2usize;
        loop {
            let suffix = format!("-{counter}");
            let max_base = MAX_PROFILE_ID_BYTES.saturating_sub(suffix.len());
            let base = &slug[..slug.len().min(max_base)];
            let candidate = format!("{base}{suffix}");
            if !self.manifest.profiles.iter().any(|p| p.id.0 == candidate) {
                return ProfileId(candidate);
            }
            counter += 1;
        }
    }
}

fn validate_accent_color(raw: &str) -> Result<String, StorageError> {
    let trimmed = raw.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(trimmed.to_ascii_lowercase());
    }
    Err(StorageError::InvalidAccentColor(raw.to_string()))
}
