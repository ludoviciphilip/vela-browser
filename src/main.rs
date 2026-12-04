#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::keyboard::{Key, ModifiersState};
use tao::window::{Icon, WindowBuilder};
use tracing::{error, info, warn};
use vela_core::ipc::{
    BrowserSnapshot, CoreEvent, HomeShortcut, ImportTargetMode, MAX_HOME_SHORTCUTS, ProfileId,
    ProfileSettings, SearchItem, SearchItemKind, SourceBrowserKind, TabId, UiCommand, UpdateState,
    encode_core_event_script, parse_ui_command,
};
use vela_core::layout::{ViewportRect, compute_viewport_rect};
use vela_core::tabs::{RestoredTabSpec, TabManager, normalize_domain};
use vela_core::url_policy::{
    is_allowed_import_url, is_allowed_navigation_url, normalize_input_to_url,
};
use vela_engine::{AppEvent, WebEngine, WryEngine};
use vela_import::{
    DiscoveredBrowserProfile, detect_external_profiles, import_chrome_profile,
    import_firefox_profile,
};
use vela_storage::{ProfileDb, ProfileRegistry, SessionTabRecord};
use vela_updater::{
    CURRENT_VERSION, ReleaseUpdateInfo, check_for_updates, cleanup_old_binary,
    download_and_install_update,
};

const DEFAULT_HOME_URL: &str = "vela://home";
const DEFAULT_NEWTAB_URL: &str = "vela://newtab";
const HIBERNATION_TICK_SECS: u64 = 15;

enum UpdaterBgMsg {
    CheckFinished {
        silent: bool,
        result: Result<Option<ReleaseUpdateInfo>, String>,
    },
    InstallFinished {
        result: Result<String, String>,
    },
}

struct BrowserController {
    registry: ProfileRegistry,
    db: ProfileDb,
    tabs: TabManager,
    engine: WryEngine,
    overlay_open: bool,
    discovered_profiles: HashMap<String, DiscoveredBrowserProfile>,
    event_proxy: EventLoopProxy<AppEvent>,
    update_tx: mpsc::Sender<UpdaterBgMsg>,
    update_rx: mpsc::Receiver<UpdaterBgMsg>,
    update_state: UpdateState,
    pending_update: Option<ReleaseUpdateInfo>,
    initial_update_checked: bool,
}

impl BrowserController {
    fn new(
        registry: ProfileRegistry,
        engine: WryEngine,
        event_proxy: EventLoopProxy<AppEvent>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let active_id = registry.active_profile_id().clone();
        let db_path = registry.profile_db_path(&active_id)?;
        let db = ProfileDb::open(&db_path)?;
        let (update_tx, update_rx) = mpsc::channel();

        let mut controller = Self {
            registry,
            db,
            tabs: TabManager::new(),
            engine,
            overlay_open: false,
            discovered_profiles: HashMap::new(),
            event_proxy,
            update_tx,
            update_rx,
            update_state: UpdateState::Idle {
                current_version: CURRENT_VERSION.to_string(),
            },
            pending_update: None,
            initial_update_checked: false,
        };
        controller.restore_active_profile_session()?;
        Ok(controller)
    }

    fn active_profile_id(&self) -> ProfileId {
        self.registry.active_profile_id().clone()
    }

    fn active_settings(&self) -> ProfileSettings {
        self.registry.active_profile().settings.clone()
    }

    fn viewport_rect(&self) -> ViewportRect {
        let (width, height) = self.engine.content_size();
        let settings = self.active_settings();
        compute_viewport_rect(
            width,
            height,
            settings.layout_mode,
            settings.sidebar_collapsed,
        )
    }

    fn sync_bounds_to_container(&self) {
        let (width, height) = self.engine.content_size();
        let _ = self.engine.set_shell_bounds(width, height);
        self.resize_active_tab_webview();
    }

    fn restore_active_profile_session(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let session = self.db.load_session()?;
        let now = Instant::now();

        self.tabs = TabManager::new();
        if session.is_empty() {
            let id = self.tabs.create_tab(
                DEFAULT_HOME_URL.to_string(),
                "Vela".to_string(),
                true,
                now,
            );
            self.ensure_tab_webview_visible(id);
        } else {
            let specs = session
                .into_iter()
                .map(|s| RestoredTabSpec {
                    url: s.url,
                    title: s.title,
                    pinned: s.pinned,
                    is_active: s.is_active,
                })
                .collect();
            if let Some(active_id) = self.tabs.restore_session_tabs(specs, now) {
                self.ensure_tab_webview_visible(active_id);
            }
        }

        self.refresh_tab_bookmarks();
        self.persist_session();
        Ok(())
    }

    fn refresh_tab_bookmarks(&mut self) {
        let Ok(bookmarked) = self.db.all_bookmarked_urls() else {
            return;
        };
        let urls: Vec<String> = self.tabs.tabs().iter().map(|t| t.url.clone()).collect();
        for u in urls {
            let is_bm = bookmarked.contains(&u);
            self.tabs.set_bookmarked_for_url(&u, is_bm);
        }
    }

    fn persist_session(&mut self) {
        let active_id = self.tabs.active_tab_id();
        let records: Vec<SessionTabRecord> = self
            .tabs
            .tabs()
            .iter()
            .map(|t| SessionTabRecord {
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                is_active: Some(t.id) == active_id,
            })
            .collect();
        if let Err(err) = self.db.save_session(&records) {
            warn!(error = %err, "failed to save session tabs");
        }
    }

    fn build_snapshot(&self) -> BrowserSnapshot {
        let active_profile_rec = self.registry.active_profile();
        let active_profile = active_profile_rec.to_summary(true);
        let profiles = self.registry.list_profiles();
        let settings = active_profile_rec.settings.clone();
        let tabs = self.tabs.to_tab_views(&settings.hibernation_whitelist);
        let (active_count, warm_count, hibernated_count) = self.tabs.counts();

        BrowserSnapshot {
            active_profile,
            profiles,
            settings,
            tabs,
            active_tab_id: self.tabs.active_tab_id(),
            active_count,
            warm_count,
            hibernated_count,
        }
    }

    fn send_event(&self, event: &CoreEvent) {
        match encode_core_event_script(event) {
            Ok(script) => {
                if let Err(err) = self.engine.evaluate_shell_script(&script) {
                    warn!(error = %err, "failed to evaluate shell IPC event script");
                }
            }
            Err(err) => warn!(error = %err, "failed to encode CoreEvent"),
        }
    }

    fn sync_state(&self) {
        let snapshot = self.build_snapshot();
        self.send_event(&CoreEvent::StateSync { snapshot });
    }

    fn send_toast(&self, message: impl Into<String>, is_error: bool) {
        self.send_event(&CoreEvent::Toast {
            message: message.into(),
            is_error,
        });
    }

    fn ensure_tab_webview_visible(&mut self, tab_id: TabId) {
        let profile_id = self.active_profile_id();
        let Some(url) = self.tabs.get(tab_id).map(|t| t.url.clone()) else {
            return;
        };

        // Home/newtab pages are rendered natively inside the Shell UI (`#home-view`),
        // saving child WebView memory until the user navigates to an external page.
        if is_shell_home_url(&url) {
            self.engine.destroy_tab_webview(&profile_id, tab_id);
            self.tabs.set_loading(tab_id, false);
            return;
        }

        let bounds = self.viewport_rect();
        if self.engine.has_tab_webview(&profile_id, tab_id) {
            let _ = self.engine.set_tab_bounds(&profile_id, tab_id, bounds);
            let _ = self
                .engine
                .set_tab_visible(&profile_id, tab_id, !self.overlay_open);
            return;
        }

        let Ok(webview_dir) = self.registry.profile_webview_dir(&profile_id) else {
            return;
        };
        if let Err(err) = self.engine.create_tab_webview(
            &profile_id,
            &webview_dir,
            tab_id,
            &url,
            bounds,
            !self.overlay_open,
        ) {
            error!(error = %err, tab_id = tab_id.0, "failed to create tab webview");
            self.send_toast(format!("Erro ao abrir aba: {err}"), true);
        }
    }

    fn open_new_tab(&mut self, raw_url: Option<String>) {
        let target_url = match raw_url {
            Some(raw) if !raw.trim().is_empty() => {
                let settings = self.active_settings();
                match normalize_input_to_url(&raw, settings.search_engine) {
                    Ok(u) => u,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                }
            }
            _ => DEFAULT_NEWTAB_URL.to_string(),
        };

        let profile_id = self.active_profile_id();
        if let Some(prev_id) = self.tabs.active_tab_id() {
            if self.engine.has_tab_webview(&profile_id, prev_id) {
                let _ = self.engine.set_tab_visible(&profile_id, prev_id, false);
            }
        }

        let title = if target_url == DEFAULT_NEWTAB_URL {
            "Nova Aba".to_string()
        } else {
            target_url.clone()
        };
        let new_id = self
            .tabs
            .create_tab(target_url, title, true, Instant::now());
        self.refresh_tab_bookmarks();
        self.ensure_tab_webview_visible(new_id);
        self.persist_session();
        self.sync_state();
    }

    fn handle_ui_command(&mut self, cmd: UiCommand) {
        match cmd {
            UiCommand::Ready => {
                self.sync_bounds_to_container();
                self.sync_state();
                self.send_event(&CoreEvent::UpdateStatus {
                    state: self.update_state.clone(),
                });
                if !self.initial_update_checked {
                    self.initial_update_checked = true;
                    if self.active_settings().auto_check_updates {
                        self.start_update_check(true);
                    }
                }
            }
            UiCommand::NewTab { url } => {
                self.open_new_tab(url);
            }
            UiCommand::ActivateTab { id } => {
                let profile_id = self.active_profile_id();
                let prev_id = self.tabs.active_tab_id();
                let Some(outcome) = self.tabs.activate_tab(id, Instant::now()) else {
                    return;
                };
                if let Some(prev) = prev_id {
                    if prev != outcome.active_id && self.engine.has_tab_webview(&profile_id, prev) {
                        let _ = self.engine.set_tab_visible(&profile_id, prev, false);
                    }
                }
                self.ensure_tab_webview_visible(outcome.active_id);
                self.persist_session();
                self.sync_state();
            }
            UiCommand::CloseTab { id } => {
                let profile_id = self.active_profile_id();
                match self.tabs.close_tab(id, false, Instant::now()) {
                    Ok(outcome) => {
                        self.engine.destroy_tab_webview(&profile_id, id);
                        if let Some((next_id, _woke)) = outcome.new_active {
                            self.ensure_tab_webview_visible(next_id);
                        } else if self.tabs.tabs().is_empty() {
                            self.open_new_tab(None);
                            return;
                        }
                        self.persist_session();
                        self.sync_state();
                    }
                    Err(err) => {
                        self.send_toast(err.to_string(), false);
                    }
                }
            }
            UiCommand::TogglePin { id } => {
                if self.tabs.toggle_pin(id).is_some() {
                    self.persist_session();
                    self.sync_state();
                }
            }
            UiCommand::HibernateTab { id } => {
                let profile_id = self.active_profile_id();
                match self.tabs.hibernate_tab(id) {
                    Ok(true) => {
                        self.engine.destroy_tab_webview(&profile_id, id);
                        self.sync_state();
                    }
                    Ok(false) => {}
                    Err(err) => {
                        self.send_toast(err.to_string(), false);
                    }
                }
            }
            UiCommand::HibernateInactive => {
                let profile_id = self.active_profile_id();
                let whitelist = self.active_settings().hibernation_whitelist;
                let ids = self.tabs.hibernate_inactive(&whitelist);
                let count = ids.len();
                for id in ids {
                    self.engine.destroy_tab_webview(&profile_id, id);
                }
                self.sync_state();
                self.send_toast(format!("{count} aba(s) hibernada(s)"), false);
            }
            UiCommand::ToggleWhitelistDomain { domain } => {
                let Some(norm) = normalize_domain(&domain) else {
                    self.send_toast("Domínio inválido", true);
                    return;
                };
                let profile_id = self.active_profile_id();
                let mut settings = self.active_settings();
                let added = if let Some(pos) = settings
                    .hibernation_whitelist
                    .iter()
                    .position(|d| normalize_domain(d).as_deref() == Some(norm.as_str()))
                {
                    settings.hibernation_whitelist.remove(pos);
                    false
                } else {
                    settings.hibernation_whitelist.push(norm.clone());
                    true
                };
                if let Err(err) = self
                    .registry
                    .update_profile_settings(&profile_id, settings)
                {
                    self.send_toast(err.to_string(), true);
                    return;
                }
                self.sync_state();
                self.send_toast(
                    if added {
                        format!("{norm} protegido contra hibernação")
                    } else {
                        format!("{norm} removido da lista de proteção")
                    },
                    false,
                );
            }
            UiCommand::Navigate { url_or_query } => {
                let settings = self.active_settings();
                let target_url = match normalize_input_to_url(&url_or_query, settings.search_engine)
                {
                    Ok(u) => u,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                let Some(active_id) = self.tabs.active_tab_id() else {
                    self.open_new_tab(Some(target_url));
                    return;
                };
                let profile_id = self.active_profile_id();
                self.tabs.set_url(active_id, target_url.clone());
                if is_shell_home_url(&target_url) {
                    self.tabs.set_title(active_id, "Nova Aba".to_string());
                    self.tabs.set_loading(active_id, false);
                    self.engine.destroy_tab_webview(&profile_id, active_id);
                } else {
                    self.tabs.set_loading(active_id, true);
                    if self.engine.has_tab_webview(&profile_id, active_id) {
                        if let Err(err) = self.engine.load_url(&profile_id, active_id, &target_url)
                        {
                            self.send_toast(err.to_string(), true);
                        }
                    } else {
                        self.ensure_tab_webview_visible(active_id);
                    }
                }
                self.refresh_tab_bookmarks();
                self.persist_session();
                self.sync_state();
            }
            UiCommand::GoBack => {
                if let Some(active_id) = self.tabs.active_tab_id() {
                    let _ = self.engine.go_back(&self.active_profile_id(), active_id);
                }
            }
            UiCommand::GoForward => {
                if let Some(active_id) = self.tabs.active_tab_id() {
                    let _ = self
                        .engine
                        .go_forward(&self.active_profile_id(), active_id);
                }
            }
            UiCommand::Reload => {
                if let Some(active_id) = self.tabs.active_tab_id() {
                    if let Some(tab) = self.tabs.get(active_id) {
                        if is_shell_home_url(&tab.url) {
                            self.tabs.set_loading(active_id, false);
                            self.sync_state();
                            return;
                        }
                    }
                    self.tabs.set_loading(active_id, true);
                    let _ = self.engine.reload(&self.active_profile_id(), active_id);
                    self.sync_state();
                }
            }
            UiCommand::ToggleBookmark => {
                let Some(active) = self.tabs.active_tab().cloned() else {
                    return;
                };
                match self.db.toggle_bookmark(&active.url, &active.title) {
                    Ok(bookmarked) => {
                        self.tabs.set_bookmarked_for_url(&active.url, bookmarked);
                        self.sync_state();
                        self.send_toast(
                            if bookmarked {
                                "Adicionado aos favoritos"
                            } else {
                                "Removido dos favoritos"
                            },
                            false,
                        );
                    }
                    Err(err) => self.send_toast(err.to_string(), true),
                }
            }
            UiCommand::SetLayout { mode } => {
                let profile_id = self.active_profile_id();
                let mut settings = self.active_settings();
                settings.layout_mode = mode;
                if let Err(err) = self
                    .registry
                    .update_profile_settings(&profile_id, settings)
                {
                    self.send_toast(err.to_string(), true);
                    return;
                }
                self.sync_bounds_to_container();
                self.sync_state();
            }
            UiCommand::ToggleSidebar => {
                let profile_id = self.active_profile_id();
                let mut settings = self.active_settings();
                settings.sidebar_collapsed = !settings.sidebar_collapsed;
                if let Err(err) = self
                    .registry
                    .update_profile_settings(&profile_id, settings)
                {
                    self.send_toast(err.to_string(), true);
                    return;
                }
                self.sync_bounds_to_container();
                self.sync_state();
            }
            UiCommand::SetOverlayOpen { open } => {
                self.overlay_open = open;
                let profile_id = self.active_profile_id();
                if open {
                    self.engine.hide_profile_tab_webviews(&profile_id);
                    let _ = self.engine.focus_shell();
                } else {
                    self.sync_bounds_to_container();
                    if let Some(active_id) = self.tabs.active_tab_id() {
                        if let Some(tab) = self.tabs.get(active_id) {
                            if !is_shell_home_url(&tab.url)
                                && self.engine.has_tab_webview(&profile_id, active_id)
                            {
                                let _ = self.engine.set_tab_visible(&profile_id, active_id, true);
                            }
                        }
                    }
                }
            }
            UiCommand::Search { query } => {
                self.handle_search(query);
            }
            UiCommand::SwitchProfile { id } => {
                self.handle_switch_profile(id);
            }
            UiCommand::CreateProfile {
                name,
                accent_color,
                theme,
            } => match self.registry.create_profile(name, accent_color, theme) {
                Ok(rec) => {
                    self.sync_state();
                    self.send_toast(format!("Perfil \"{}\" criado", rec.name), false);
                }
                Err(err) => self.send_toast(err.to_string(), true),
            },
            UiCommand::DeleteProfile { id } => {
                let was_active = self.active_profile_id() == id;
                match self.registry.delete_profile(&id) {
                    Ok(fallback_id) => {
                        self.engine.destroy_profile_webviews(&id);
                        if was_active {
                            if let Err(err) = self.reopen_db_and_restore(&fallback_id) {
                                self.send_toast(err.to_string(), true);
                                return;
                            }
                        }
                        self.sync_state();
                        self.send_toast("Perfil excluído", false);
                    }
                    Err(err) => self.send_toast(err.to_string(), true),
                }
            }
            UiCommand::UpdateSettings { settings } => {
                let profile_id = self.active_profile_id();
                if let Err(err) = self
                    .registry
                    .update_profile_settings(&profile_id, settings)
                {
                    self.send_toast(err.to_string(), true);
                    return;
                }
                self.resize_active_tab_webview();
                self.sync_state();
                self.send_toast("Configurações salvas", false);
            }
            UiCommand::DetectExternalProfiles => {
                let discovered = detect_external_profiles();
                let summaries = discovered.iter().map(|d| d.summary.clone()).collect();
                self.discovered_profiles = discovered
                    .into_iter()
                    .map(|d| (d.summary.id.clone(), d))
                    .collect();
                self.send_event(&CoreEvent::ExternalProfilesDetected {
                    profiles: summaries,
                });
            }
            UiCommand::ImportExternalProfile {
                detected_id,
                mode,
                new_profile_name,
                import_bookmarks,
                import_history,
            } => {
                self.handle_import_external(
                    detected_id,
                    mode,
                    new_profile_name,
                    import_bookmarks,
                    import_history,
                );
            }
            UiCommand::CheckForUpdates => {
                self.start_update_check(false);
            }
            UiCommand::InstallUpdate => {
                self.start_update_install();
            }
            UiCommand::AddHomeShortcut { title, url } => {
                self.handle_add_home_shortcut(title, url);
            }
            UiCommand::UpdateHomeShortcut { id, title, url } => {
                self.handle_update_home_shortcut(id, title, url);
            }
            UiCommand::RemoveHomeShortcut { id } => {
                self.handle_remove_home_shortcut(id);
            }
        }
    }

    fn normalize_shortcut_url(&self, raw_url: &str) -> Result<String, String> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return Err("Informe a URL do atalho".to_string());
        }
        let settings = self.active_settings();
        let candidate = normalize_input_to_url(trimmed, settings.search_engine)
            .map_err(|e| e.to_string())?;
        let parsed = is_allowed_import_url(&candidate).map_err(|e| e.to_string())?;
        Ok(parsed.to_string())
    }

    fn handle_add_home_shortcut(&mut self, title: String, raw_url: String) {
        let clean_title = title.trim().to_string();
        if clean_title.is_empty() {
            self.send_toast("Informe um nome para o atalho", true);
            return;
        }
        let url = match self.normalize_shortcut_url(&raw_url) {
            Ok(u) => u,
            Err(err) => {
                self.send_toast(err, true);
                return;
            }
        };

        let profile_id = self.active_profile_id();
        let mut settings = self.active_settings();
        if settings.home_shortcuts.len() >= MAX_HOME_SHORTCUTS {
            self.send_toast(
                format!("Limite de {MAX_HOME_SHORTCUTS} atalhos atingido"),
                true,
            );
            return;
        }

        let mut base_id: String = clean_title
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        base_id = base_id.trim_matches('-').to_string();
        if base_id.is_empty() {
            base_id = "shortcut".to_string();
        }
        let mut candidate_id = base_id.clone();
        let mut suffix = 2usize;
        while settings.home_shortcuts.iter().any(|s| s.id == candidate_id) {
            candidate_id = format!("{base_id}-{suffix}");
            suffix += 1;
        }

        settings.home_shortcuts.push(HomeShortcut {
            id: candidate_id,
            title: clean_title,
            url,
        });
        if let Err(err) = self
            .registry
            .update_profile_settings(&profile_id, settings)
        {
            self.send_toast(err.to_string(), true);
            return;
        }
        self.sync_state();
        self.send_toast("Atalho adicionado à tela inicial", false);
    }

    fn handle_update_home_shortcut(&mut self, id: String, title: String, raw_url: String) {
        let clean_title = title.trim().to_string();
        if clean_title.is_empty() {
            self.send_toast("Informe um nome para o atalho", true);
            return;
        }
        let url = match self.normalize_shortcut_url(&raw_url) {
            Ok(u) => u,
            Err(err) => {
                self.send_toast(err, true);
                return;
            }
        };

        let profile_id = self.active_profile_id();
        let mut settings = self.active_settings();
        let Some(existing) = settings.home_shortcuts.iter_mut().find(|s| s.id == id) else {
            self.send_toast("Atalho não encontrado", true);
            return;
        };
        existing.title = clean_title;
        existing.url = url;

        if let Err(err) = self
            .registry
            .update_profile_settings(&profile_id, settings)
        {
            self.send_toast(err.to_string(), true);
            return;
        }
        self.sync_state();
        self.send_toast("Atalho atualizado", false);
    }

    fn handle_remove_home_shortcut(&mut self, id: String) {
        let profile_id = self.active_profile_id();
        let mut settings = self.active_settings();
        let before = settings.home_shortcuts.len();
        settings.home_shortcuts.retain(|s| s.id != id);
        if settings.home_shortcuts.len() == before {
            return;
        }
        if let Err(err) = self
            .registry
            .update_profile_settings(&profile_id, settings)
        {
            self.send_toast(err.to_string(), true);
            return;
        }
        self.sync_state();
        self.send_toast("Atalho removido", false);
    }

    fn trigger_global_shortcut(&self, action: &str) {
        if matches!(
            action,
            "focus_omnibox" | "command_palette" | "profiles" | "settings" | "escape"
        ) {
            let _ = self.engine.focus_shell();
        }
        self.send_event(&CoreEvent::ShortcutTriggered {
            action: action.to_string(),
        });
    }

    fn set_update_state(&mut self, state: UpdateState) {
        self.update_state = state.clone();
        self.send_event(&CoreEvent::UpdateStatus { state });
    }

    fn start_update_check(&mut self, silent: bool) {
        if matches!(
            self.update_state,
            UpdateState::Checking { .. } | UpdateState::Installing { .. }
        ) {
            return;
        }
        self.set_update_state(UpdateState::Checking {
            current_version: CURRENT_VERSION.to_string(),
        });
        let tx = self.update_tx.clone();
        let proxy = self.event_proxy.clone();
        std::thread::spawn(move || {
            let result = check_for_updates(CURRENT_VERSION).map_err(|e| e.to_string());
            let _ = tx.send(UpdaterBgMsg::CheckFinished { silent, result });
            let _ = proxy.send_event(AppEvent::BackgroundUpdateReady);
        });
    }

    fn start_update_install(&mut self) {
        if matches!(self.update_state, UpdateState::Installing { .. }) {
            return;
        }
        let Some(info) = self.pending_update.clone() else {
            self.send_toast("Nenhuma atualização pronta para instalar.", true);
            return;
        };
        let target_version = info.version.clone();
        self.set_update_state(UpdateState::Installing {
            current_version: CURRENT_VERSION.to_string(),
            version: target_version,
        });
        let tx = self.update_tx.clone();
        let proxy = self.event_proxy.clone();
        std::thread::spawn(move || {
            let result = download_and_install_update(&info).map_err(|e| e.to_string());
            let _ = tx.send(UpdaterBgMsg::InstallFinished { result });
            let _ = proxy.send_event(AppEvent::BackgroundUpdateReady);
        });
    }

    fn drain_updater_messages(&mut self) {
        while let Ok(msg) = self.update_rx.try_recv() {
            match msg {
                UpdaterBgMsg::CheckFinished { silent, result } => match result {
                    Ok(Some(info)) => {
                        let version = info.version.clone();
                        let release_notes = info.release_notes.clone();
                        let asset_name = info.asset_name.clone();
                        self.pending_update = Some(info);
                        self.set_update_state(UpdateState::Available {
                            current_version: CURRENT_VERSION.to_string(),
                            version: version.clone(),
                            release_notes,
                            asset_name,
                        });
                        self.send_toast(
                            format!("Nova versão v{version} disponível nas Releases!"),
                            false,
                        );
                    }
                    Ok(None) => {
                        self.pending_update = None;
                        self.set_update_state(UpdateState::UpToDate {
                            current_version: CURRENT_VERSION.to_string(),
                        });
                        if !silent {
                            self.send_toast(
                                format!("Vela v{CURRENT_VERSION} já está atualizado."),
                                false,
                            );
                        }
                    }
                    Err(err) => {
                        if silent {
                            self.set_update_state(UpdateState::Idle {
                                current_version: CURRENT_VERSION.to_string(),
                            });
                        } else {
                            self.set_update_state(UpdateState::Error {
                                current_version: CURRENT_VERSION.to_string(),
                                message: err.clone(),
                            });
                            self.send_toast(format!("Erro ao verificar atualizações: {err}"), true);
                        }
                    }
                },
                UpdaterBgMsg::InstallFinished { result } => match result {
                    Ok(version) => {
                        self.pending_update = None;
                        self.set_update_state(UpdateState::Installed {
                            current_version: CURRENT_VERSION.to_string(),
                            version: version.clone(),
                        });
                        self.send_toast(
                            format!("Vela v{version} instalado! Reinicie o navegador para aplicar."),
                            false,
                        );
                    }
                    Err(err) => {
                        self.set_update_state(UpdateState::Error {
                            current_version: CURRENT_VERSION.to_string(),
                            message: err.clone(),
                        });
                        self.send_toast(format!("Falha ao atualizar: {err}"), true);
                    }
                },
            }
        }
    }

    fn handle_search(&self, query: String) {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let q_lower = query.trim().to_ascii_lowercase();

        for tab in self.tabs.tabs() {
            if q_lower.is_empty()
                || tab.title.to_ascii_lowercase().contains(&q_lower)
                || tab.url.to_ascii_lowercase().contains(&q_lower)
            {
                seen.insert(tab.url.clone());
                items.push(SearchItem {
                    kind: SearchItemKind::OpenTab,
                    title: tab.title.clone(),
                    url: tab.url.clone(),
                    tab_id: Some(tab.id),
                    lifecycle: Some(tab.lifecycle.kind()),
                    pinned: tab.pinned,
                });
            }
        }

        if let Ok(db_items) = self.db.search(&query, 20) {
            for item in db_items {
                if seen.insert(item.url.clone()) {
                    items.push(item);
                }
                if items.len() >= 25 {
                    break;
                }
            }
        }

        self.send_event(&CoreEvent::SearchResults { query, items });
    }

    fn handle_switch_profile(&mut self, id: ProfileId) {
        let old_id = self.active_profile_id();
        if old_id == id {
            return;
        }
        self.persist_session();
        self.engine.destroy_profile_webviews(&old_id);

        if let Err(err) = self.registry.switch_profile(&id) {
            self.send_toast(err.to_string(), true);
            return;
        }
        if let Err(err) = self.reopen_db_and_restore(&id) {
            self.send_toast(err.to_string(), true);
            return;
        }
        self.sync_state();
    }

    fn reopen_db_and_restore(
        &mut self,
        profile_id: &ProfileId,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let db_path = self.registry.profile_db_path(profile_id)?;
        self.db = ProfileDb::open(&db_path)?;
        self.restore_active_profile_session()?;
        Ok(())
    }

    fn handle_import_external(
        &mut self,
        detected_id: String,
        mode: ImportTargetMode,
        new_profile_name: Option<String>,
        import_bookmarks: bool,
        import_history: bool,
    ) {
        let Some(discovered) = self.discovered_profiles.get(&detected_id).cloned() else {
            self.send_toast("Perfil externo não encontrado. Detecte novamente.", true);
            return;
        };

        let imported = match discovered.summary.browser {
            SourceBrowserKind::Firefox => import_firefox_profile(&discovered.profile_dir),
            SourceBrowserKind::Chrome
            | SourceBrowserKind::Chromium
            | SourceBrowserKind::Brave
            | SourceBrowserKind::Edge => import_chrome_profile(&discovered.profile_dir),
        };

        let data = match imported {
            Ok(d) => d,
            Err(err) => {
                self.send_toast(format!("Falha ao importar: {err}"), true);
                return;
            }
        };

        let bookmarks = if import_bookmarks {
            data.bookmarks
        } else {
            Vec::new()
        };
        let history = if import_history {
            data.history
        } else {
            Vec::new()
        };

        let (target_profile_id, target_profile_name, created_new_profile, counts) = match mode {
            ImportTargetMode::NewProfile => {
                let desired_name = new_profile_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&discovered.summary.name)
                    .to_string();
                let accent = discovered
                    .summary
                    .accent_color
                    .clone()
                    .unwrap_or_else(|| "#3b82f6".to_string());
                let theme = self.active_settings().theme;
                let created = match self.registry.create_profile(desired_name, accent, theme) {
                    Ok(rec) => rec,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                let db_path = match self.registry.profile_db_path(&created.id) {
                    Ok(p) => p,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                let mut target_db = match ProfileDb::open(&db_path) {
                    Ok(db) => db,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                let res = match target_db.bulk_import(&bookmarks, &history) {
                    Ok(c) => c,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                (created.id, created.name, true, res)
            }
            ImportTargetMode::MergeCurrent => {
                let res = match self.db.bulk_import(&bookmarks, &history) {
                    Ok(c) => c,
                    Err(err) => {
                        self.send_toast(err.to_string(), true);
                        return;
                    }
                };
                self.refresh_tab_bookmarks();
                let active = self.registry.active_profile();
                (active.id.clone(), active.name.clone(), false, res)
            }
        };

        let summary = vela_core::ipc::ImportSummary {
            source_browser: discovered.summary.browser,
            source_name: discovered.summary.name,
            target_profile_id,
            target_profile_name,
            created_new_profile,
            bookmarks_imported: counts.0,
            history_imported: counts.1,
        };
        self.send_event(&CoreEvent::ImportCompleted { summary });
        self.sync_state();
        self.send_toast(
            format!(
                "Importados {} favorito(s) e {} item(ns) de histórico",
                counts.0, counts.1
            ),
            false,
        );
    }

    fn resize_active_tab_webview(&self) {
        let profile_id = self.active_profile_id();
        let bounds = self.viewport_rect();
        if let Some(active_id) = self.tabs.active_tab_id() {
            if self.engine.has_tab_webview(&profile_id, active_id) {
                let _ = self.engine.set_tab_bounds(&profile_id, active_id, bounds);
            }
        }
    }

    fn handle_page_load(&mut self, profile_id: ProfileId, tab_id: TabId, is_finished: bool, url: String) {
        if profile_id != self.active_profile_id() {
            return;
        }
        self.tabs.set_loading(tab_id, !is_finished);

        // `load_html` for `vela://` reports `about:blank` from WebKit; keep the `vela://` URL
        let current_is_vela = self
            .tabs
            .get(tab_id)
            .is_some_and(|t| t.url.starts_with("vela://"));
        if !(current_is_vela && url == "about:blank") && is_allowed_navigation_url(&url).is_ok() {
            self.tabs.set_url(tab_id, url.clone());
        }

        if is_finished {
            if let Some(tab) = self.tabs.get(tab_id).cloned() {
                let _ = self.db.record_visit(&tab.url, &tab.title);
                let is_bm = self.db.is_bookmarked(&tab.url).unwrap_or(false);
                self.tabs.set_bookmarked_for_url(&tab.url, is_bm);
            }
            self.persist_session();
        }

        let whitelist = self.active_settings().hibernation_whitelist;
        if let Some(tab_view) = self
            .tabs
            .to_tab_views(&whitelist)
            .into_iter()
            .find(|t| t.id == tab_id)
        {
            self.send_event(&CoreEvent::TabUpdated { tab: tab_view });
        }
    }

    fn handle_title_changed(&mut self, profile_id: ProfileId, tab_id: TabId, title: String) {
        if profile_id != self.active_profile_id() {
            return;
        }
        let clean = title.trim();
        if clean.is_empty() {
            return;
        }
        self.tabs.set_title(tab_id, clean.to_string());
        let whitelist = self.active_settings().hibernation_whitelist;
        if let Some(tab_view) = self
            .tabs
            .to_tab_views(&whitelist)
            .into_iter()
            .find(|t| t.id == tab_id)
        {
            self.send_event(&CoreEvent::TabUpdated { tab: tab_view });
        }
    }

    fn handle_hibernation_tick(&mut self) {
        let profile_id = self.active_profile_id();
        let settings = self.active_settings();
        let hibernated = self.tabs.tick_hibernation(Instant::now(), &settings);
        if hibernated.is_empty() {
            return;
        }
        for id in &hibernated {
            self.engine.destroy_tab_webview(&profile_id, *id);
        }
        info!(count = hibernated.len(), "hibernated idle/LRU tabs");
        self.sync_state();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    cleanup_old_binary();

    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window_icon = Icon::from_rgba(
        include_bytes!("../assets/icons/vela-64.rgba").to_vec(),
        64,
        64,
    )
    .ok();

    let window = WindowBuilder::new()
        .with_title("Vela Browser")
        .with_window_icon(window_icon)
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        .build(&event_loop)?;

    let registry = ProfileRegistry::open_default()?;
    let shell_html = vela_ui::build_shell_html();
    let engine = WryEngine::new(window, &shell_html, proxy.clone())?;
    let mut controller = BrowserController::new(registry, engine, proxy.clone())?;

    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(HIBERNATION_TICK_SECS));
            if proxy.send_event(AppEvent::HibernationTick).is_err() {
                break;
            }
        }
    });

    let mut modifiers = ModifiersState::empty();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                controller.persist_session();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::ModifiersChanged(new_mods),
                ..
            } => {
                modifiers = new_mods;
            }
            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { event, .. },
                ..
            } if event.state == ElementState::Pressed && !event.repeat => {
                if let Some(action) = match_shortcut(&event.logical_key, modifiers) {
                    #[cfg(target_os = "linux")]
                    let should_dispatch = action == "escape";
                    #[cfg(not(target_os = "linux"))]
                    let should_dispatch = true;

                    if should_dispatch {
                        controller.trigger_global_shortcut(action);
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => {
                controller.sync_bounds_to_container();
            }
            Event::UserEvent(app_event) => match app_event {
                AppEvent::IpcRaw(raw) => match parse_ui_command(&raw) {
                    Ok(cmd) => controller.handle_ui_command(cmd),
                    Err(err) => {
                        warn!(error = %err, "rejected invalid IPC payload");
                        controller.send_toast("Comando IPC inválido", true);
                    }
                },
                AppEvent::PageLoad {
                    profile_id,
                    tab_id,
                    is_finished,
                    url,
                } => controller.handle_page_load(profile_id, tab_id, is_finished, url),
                AppEvent::TitleChanged {
                    profile_id,
                    tab_id,
                    title,
                } => controller.handle_title_changed(profile_id, tab_id, title),
                AppEvent::OpenUrlInNewTab { profile_id, url } => {
                    if profile_id == controller.active_profile_id() {
                        controller.open_new_tab(Some(url));
                    }
                }
                AppEvent::HibernationTick => controller.handle_hibernation_tick(),
                AppEvent::BackgroundUpdateReady => controller.drain_updater_messages(),
                AppEvent::ContainerResized { width, height } => {
                    let _ = controller.engine.set_shell_bounds(width, height);
                    controller.resize_active_tab_webview();
                }
                AppEvent::GlobalShortcut(action) => controller.trigger_global_shortcut(action),
            },
            _ => {}
        }
    });
}

fn is_shell_home_url(url: &str) -> bool {
    matches!(
        url.trim(),
        "vela://home" | "vela://home/" | "vela://newtab" | "vela://newtab/"
    )
}

fn match_shortcut(key: &Key, modifiers: ModifiersState) -> Option<&'static str> {
    if matches!(key, Key::Escape) {
        return Some("escape");
    }

    let primary = (modifiers.control_key() || modifiers.super_key()) && !modifiers.alt_key();
    if !primary {
        return None;
    }

    if matches!(key, Key::Tab) {
        return Some(if modifiers.shift_key() {
            "prev_tab"
        } else {
            "next_tab"
        });
    }

    if let Key::Character(s) = key {
        let lower = s.to_ascii_lowercase();
        if modifiers.shift_key() {
            return match lower.as_str() {
                "m" => Some("profiles"),
                "h" => Some("hibernate_inactive"),
                _ => None,
            };
        }
        return match lower.as_str() {
            "t" => Some("new_tab"),
            "w" => Some("close_tab"),
            "l" => Some("focus_omnibox"),
            "r" => Some("reload"),
            "b" => Some("toggle_sidebar"),
            "k" => Some("command_palette"),
            "," => Some("settings"),
            _ => None,
        };
    }

    None
}
