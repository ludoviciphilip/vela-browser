use serde::{Deserialize, Serialize};

pub const MAX_IPC_BYTES: usize = 64 * 1024;
pub const MAX_URL_BYTES: usize = 8192;
pub const MAX_QUERY_BYTES: usize = 2048;
pub const MAX_NAME_BYTES: usize = 128;
pub const MAX_PROFILE_ID_BYTES: usize = 64;
pub const MAX_SHORTCUT_TITLE_BYTES: usize = 64;
pub const MAX_SHORTCUT_ID_BYTES: usize = 64;
pub const MAX_HOME_SHORTCUTS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabLifecycleKind {
    Active,
    Warm,
    Hibernated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeKind {
    VelaDark,
    VelaLight,
    Midnight,
    Nord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    DuckDuckGo,
    Google,
    Brave,
    Startpage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceBrowserKind {
    Chrome,
    Chromium,
    Brave,
    Edge,
    Firefox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportTargetMode {
    NewProfile,
    MergeCurrent,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeShortcut {
    pub id: String,
    pub title: String,
    pub url: String,
}

pub fn default_home_shortcuts() -> Vec<HomeShortcut> {
    vec![
        HomeShortcut {
            id: "google".to_string(),
            title: "Google".to_string(),
            url: "https://www.google.com".to_string(),
        },
        HomeShortcut {
            id: "github".to_string(),
            title: "GitHub".to_string(),
            url: "https://github.com".to_string(),
        },
        HomeShortcut {
            id: "youtube".to_string(),
            title: "YouTube".to_string(),
            url: "https://www.youtube.com".to_string(),
        },
        HomeShortcut {
            id: "wikipedia".to_string(),
            title: "Wikipedia".to_string(),
            url: "https://www.wikipedia.org".to_string(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSettings {
    pub theme: ThemeKind,
    pub accent_color: String,
    pub layout_mode: LayoutMode,
    pub sidebar_collapsed: bool,
    pub idle_timeout_secs: u64,
    pub max_warm_tabs: usize,
    pub show_hibernated_badge: bool,
    pub search_engine: SearchEngine,
    pub hibernation_whitelist: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_home_shortcuts")]
    pub home_shortcuts: Vec<HomeShortcut>,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            theme: ThemeKind::VelaDark,
            accent_color: "#3b82f6".to_string(),
            layout_mode: LayoutMode::Vertical,
            sidebar_collapsed: false,
            idle_timeout_secs: 300,
            max_warm_tabs: 4,
            show_hibernated_badge: true,
            search_engine: SearchEngine::Google,
            hibernation_whitelist: Vec::new(),
            auto_check_updates: true,
            home_shortcuts: default_home_shortcuts(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateState {
    Idle {
        current_version: String,
    },
    Checking {
        current_version: String,
    },
    UpToDate {
        current_version: String,
    },
    Available {
        current_version: String,
        version: String,
        release_notes: String,
        asset_name: String,
    },
    Installing {
        current_version: String,
        version: String,
    },
    Installed {
        current_version: String,
        version: String,
    },
    Error {
        current_version: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabView {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub lifecycle: TabLifecycleKind,
    pub pinned: bool,
    pub is_loading: bool,
    pub is_bookmarked: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_whitelisted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub id: ProfileId,
    pub name: String,
    pub accent_color: String,
    pub theme: ThemeKind,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserSnapshot {
    pub active_profile: ProfileSummary,
    pub profiles: Vec<ProfileSummary>,
    pub settings: ProfileSettings,
    pub tabs: Vec<TabView>,
    pub active_tab_id: Option<TabId>,
    pub active_count: usize,
    pub warm_count: usize,
    pub hibernated_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchItemKind {
    OpenTab,
    Bookmark,
    History,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchItem {
    pub kind: SearchItemKind,
    pub title: String,
    pub url: String,
    pub tab_id: Option<TabId>,
    pub lifecycle: Option<TabLifecycleKind>,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedBrowserProfile {
    pub id: String,
    pub browser: SourceBrowserKind,
    pub name: String,
    pub display_path: String,
    pub accent_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSummary {
    pub source_browser: SourceBrowserKind,
    pub source_name: String,
    pub target_profile_id: ProfileId,
    pub target_profile_name: String,
    pub created_new_profile: bool,
    pub bookmarks_imported: usize,
    pub history_imported: usize,
}

/// Comandos enviados pela Shell UI para o núcleo Rust via IPC.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiCommand {
    Ready,
    NewTab {
        url: Option<String>,
    },
    ActivateTab {
        id: TabId,
    },
    CloseTab {
        id: TabId,
    },
    TogglePin {
        id: TabId,
    },
    HibernateTab {
        id: TabId,
    },
    HibernateInactive,
    ToggleWhitelistDomain {
        domain: String,
    },
    Navigate {
        url_or_query: String,
    },
    GoBack,
    GoForward,
    Reload,
    ToggleBookmark,
    SetLayout {
        mode: LayoutMode,
    },
    ToggleSidebar,
    SetOverlayOpen {
        open: bool,
    },
    Search {
        query: String,
    },
    SwitchProfile {
        id: ProfileId,
    },
    CreateProfile {
        name: String,
        accent_color: String,
        theme: ThemeKind,
    },
    DeleteProfile {
        id: ProfileId,
    },
    UpdateSettings {
        settings: ProfileSettings,
    },
    DetectExternalProfiles,
    ImportExternalProfile {
        detected_id: String,
        mode: ImportTargetMode,
        new_profile_name: Option<String>,
        import_bookmarks: bool,
        import_history: bool,
    },
    CheckForUpdates,
    InstallUpdate,
    AddHomeShortcut {
        title: String,
        url: String,
    },
    UpdateHomeShortcut {
        id: String,
        title: String,
        url: String,
    },
    RemoveHomeShortcut {
        id: String,
    },
}

/// Eventos enviados pelo núcleo Rust para a Shell UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    StateSync {
        snapshot: BrowserSnapshot,
    },
    TabUpdated {
        tab: TabView,
    },
    SearchResults {
        query: String,
        items: Vec<SearchItem>,
    },
    ExternalProfilesDetected {
        profiles: Vec<DetectedBrowserProfile>,
    },
    ImportCompleted {
        summary: ImportSummary,
    },
    UpdateStatus {
        state: UpdateState,
    },
    Toast {
        message: String,
        is_error: bool,
    },
    ShortcutTriggered {
        action: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum IpcParseError {
    #[error("payload IPC excede o limite de {MAX_IPC_BYTES} bytes")]
    PayloadTooLarge,
    #[error("JSON IPC inválido: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("campo excede o limite permitido: {0}")]
    FieldTooLong(&'static str),
    #[error("caractere de controle inválido no campo {0}")]
    ControlChars(&'static str),
}

pub fn parse_ui_command(raw: &str) -> Result<UiCommand, IpcParseError> {
    if raw.len() > MAX_IPC_BYTES {
        return Err(IpcParseError::PayloadTooLarge);
    }
    let cmd: UiCommand = serde_json::from_str(raw)?;
    validate_ui_command(&cmd)?;
    Ok(cmd)
}

fn check_str(value: &str, max_bytes: usize, field: &'static str) -> Result<(), IpcParseError> {
    if value.len() > max_bytes {
        return Err(IpcParseError::FieldTooLong(field));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(IpcParseError::ControlChars(field));
    }
    Ok(())
}

fn validate_ui_command(cmd: &UiCommand) -> Result<(), IpcParseError> {
    match cmd {
        UiCommand::NewTab { url: Some(u) } => check_str(u, MAX_URL_BYTES, "url"),
        UiCommand::Navigate { url_or_query } => check_str(url_or_query, MAX_URL_BYTES, "url_or_query"),
        UiCommand::Search { query } => check_str(query, MAX_QUERY_BYTES, "query"),
        UiCommand::ToggleWhitelistDomain { domain } => check_str(domain, MAX_NAME_BYTES, "domain"),
        UiCommand::SwitchProfile { id } | UiCommand::DeleteProfile { id } => {
            check_str(&id.0, MAX_PROFILE_ID_BYTES, "profile_id")
        }
        UiCommand::CreateProfile {
            name, accent_color, ..
        } => {
            check_str(name, MAX_NAME_BYTES, "name")?;
            check_str(accent_color, 32, "accent_color")
        }
        UiCommand::UpdateSettings { settings } => {
            check_str(&settings.accent_color, 32, "accent_color")?;
            for domain in &settings.hibernation_whitelist {
                check_str(domain, MAX_NAME_BYTES, "whitelist_domain")?;
            }
            if settings.home_shortcuts.len() > MAX_HOME_SHORTCUTS {
                return Err(IpcParseError::FieldTooLong("home_shortcuts"));
            }
            for sc in &settings.home_shortcuts {
                check_str(&sc.id, MAX_SHORTCUT_ID_BYTES, "shortcut_id")?;
                check_str(&sc.title, MAX_SHORTCUT_TITLE_BYTES, "shortcut_title")?;
                check_str(&sc.url, MAX_URL_BYTES, "shortcut_url")?;
            }
            Ok(())
        }
        UiCommand::AddHomeShortcut { title, url } => {
            check_str(title, MAX_SHORTCUT_TITLE_BYTES, "title")?;
            check_str(url, MAX_URL_BYTES, "url")
        }
        UiCommand::UpdateHomeShortcut { id, title, url } => {
            check_str(id, MAX_SHORTCUT_ID_BYTES, "id")?;
            check_str(title, MAX_SHORTCUT_TITLE_BYTES, "title")?;
            check_str(url, MAX_URL_BYTES, "url")
        }
        UiCommand::RemoveHomeShortcut { id } => check_str(id, MAX_SHORTCUT_ID_BYTES, "id"),
        UiCommand::ImportExternalProfile {
            detected_id,
            new_profile_name,
            ..
        } => {
            check_str(detected_id, MAX_NAME_BYTES, "detected_id")?;
            if let Some(name) = new_profile_name {
                check_str(name, MAX_NAME_BYTES, "new_profile_name")?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Serializa um `CoreEvent` para invocação segura de `window.__velaOnEvent(...)`
/// escapando separadores Unicode U+2028 e U+2029.
pub fn encode_core_event_script(event: &CoreEvent) -> Result<String, serde_json::Error> {
    let json = serde_json::to_string(event)?;
    let safe_json = json
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    Ok(format!("window.__velaOnEvent && window.__velaOnEvent({safe_json});"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_uses_google_and_seed_shortcuts() {
        let settings = ProfileSettings::default();
        assert_eq!(settings.search_engine, SearchEngine::Google);
        assert_eq!(settings.home_shortcuts.len(), 4);
        assert_eq!(settings.home_shortcuts[0].title, "Google");
    }

    #[test]
    fn parses_home_shortcut_commands_and_enforces_limits() {
        let add_ok = parse_ui_command(
            r#"{"type":"add_home_shortcut","title":"Rust","url":"https://www.rust-lang.org"}"#,
        );
        assert!(matches!(add_ok, Ok(UiCommand::AddHomeShortcut { .. })));

        let upd_ok = parse_ui_command(
            r#"{"type":"update_home_shortcut","id":"google","title":"G","url":"https://google.com"}"#,
        );
        assert!(matches!(upd_ok, Ok(UiCommand::UpdateHomeShortcut { .. })));

        let rem_ok = parse_ui_command(r#"{"type":"remove_home_shortcut","id":"google"}"#);
        assert!(matches!(rem_ok, Ok(UiCommand::RemoveHomeShortcut { .. })));

        let too_long_title = format!(
            r#"{{"type":"add_home_shortcut","title":"{}","url":"https://example.com"}}"#,
            "a".repeat(MAX_SHORTCUT_TITLE_BYTES + 1)
        );
        assert!(matches!(
            parse_ui_command(&too_long_title),
            Err(IpcParseError::FieldTooLong("title"))
        ));
    }
}
