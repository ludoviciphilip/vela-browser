use std::time::Instant;
use url::Url;

use crate::ipc::{ProfileSettings, TabId, TabLifecycleKind, TabView};

#[derive(Debug, Clone, PartialEq)]
pub struct TabSnapshot {
    pub url: String,
    pub title: String,
    pub scroll_y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TabLifecycle {
    Active,
    Warm { last_active: Instant },
    Hibernated { snapshot: TabSnapshot },
}

impl TabLifecycle {
    pub fn kind(&self) -> TabLifecycleKind {
        match self {
            TabLifecycle::Active => TabLifecycleKind::Active,
            TabLifecycle::Warm { .. } => TabLifecycleKind::Warm,
            TabLifecycle::Hibernated { .. } => TabLifecycleKind::Hibernated,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabState {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub is_loading: bool,
    pub is_bookmarked: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub lifecycle: TabLifecycle,
    pub last_used_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredTabSpec {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivateOutcome {
    pub previous_active: Option<TabId>,
    pub active_id: TabId,
    pub woke_from_hibernation: bool,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseTabOutcome {
    pub closed_id: TabId,
    pub was_active: bool,
    pub new_active: Option<(TabId, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CloseTabError {
    #[error("aba não encontrada")]
    NotFound,
    #[error("desfixe a aba antes de fechar")]
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HibernateError {
    #[error("aba não encontrada")]
    NotFound,
    #[error("a aba ativa não pode ser hibernada")]
    IsActive,
    #[error("abas fixadas não são hibernadas")]
    IsPinned,
}

#[derive(Debug, Default)]
pub struct TabManager {
    tabs: Vec<TabState>,
    active_tab_id: Option<TabId>,
    next_id: u64,
    seq: u64,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active_tab_id: None,
            next_id: 1,
            seq: 1,
        }
    }

    pub fn tabs(&self) -> &[TabState] {
        &self.tabs
    }

    pub fn active_tab_id(&self) -> Option<TabId> {
        self.active_tab_id
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        let id = self.active_tab_id?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get(&self, id: TabId) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn alloc_id(&mut self) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        id
    }

    fn bump_seq(&mut self) -> u64 {
        let s = self.seq;
        self.seq += 1;
        s
    }

    /// Creates a new tab. When `activate` is true, any previous active tab moves to `Warm`.
    pub fn create_tab(
        &mut self,
        url: String,
        title: String,
        activate: bool,
        now: Instant,
    ) -> TabId {
        let id = self.alloc_id();
        let seq = self.bump_seq();

        if activate {
            if let Some(prev_id) = self.active_tab_id {
                if let Some(prev) = self.tabs.iter_mut().find(|t| t.id == prev_id) {
                    if matches!(prev.lifecycle, TabLifecycle::Active) {
                        prev.lifecycle = TabLifecycle::Warm { last_active: now };
                    }
                }
            }
            self.active_tab_id = Some(id);
        }

        let lifecycle = if activate {
            TabLifecycle::Active
        } else {
            TabLifecycle::Warm { last_active: now }
        };

        self.tabs.push(TabState {
            id,
            url,
            title,
            pinned: false,
            is_loading: true,
            is_bookmarked: false,
            can_go_back: false,
            can_go_forward: false,
            lifecycle,
            last_used_seq: seq,
        });

        id
    }

    /// Restores saved session tabs lazily: only one tab starts as `Active`,
    /// while all others start as `Hibernated` without allocating WebViews.
    pub fn restore_session_tabs(
        &mut self,
        specs: Vec<RestoredTabSpec>,
        _now: Instant,
    ) -> Option<TabId> {
        self.tabs.clear();
        self.active_tab_id = None;

        if specs.is_empty() {
            return None;
        }

        let active_idx = specs
            .iter()
            .position(|s| s.is_active)
            .unwrap_or(0);

        for (idx, spec) in specs.into_iter().enumerate() {
            let id = self.alloc_id();
            let seq = self.bump_seq();
            let is_active = idx == active_idx;
            if is_active {
                self.active_tab_id = Some(id);
            }
            let lifecycle = if is_active {
                TabLifecycle::Active
            } else {
                TabLifecycle::Hibernated {
                    snapshot: TabSnapshot {
                        url: spec.url.clone(),
                        title: spec.title.clone(),
                        scroll_y: 0.0,
                    },
                }
            };

            self.tabs.push(TabState {
                id,
                url: spec.url,
                title: spec.title,
                pinned: spec.pinned,
                is_loading: is_active,
                is_bookmarked: false,
                can_go_back: false,
                can_go_forward: false,
                lifecycle,
                last_used_seq: seq,
            });
        }

        self.active_tab_id
    }

    /// Activates the given tab, moving the previous active tab to `Warm`.
    pub fn activate_tab(&mut self, id: TabId, now: Instant) -> Option<ActivateOutcome> {
        if !self.tabs.iter().any(|t| t.id == id) {
            return None;
        }

        let previous_active = self.active_tab_id;
        if previous_active == Some(id) {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.lifecycle = TabLifecycle::Active;
                return Some(ActivateOutcome {
                    previous_active,
                    active_id: id,
                    woke_from_hibernation: false,
                    url: tab.url.clone(),
                });
            }
        }

        if let Some(prev_id) = previous_active {
            let seq = self.bump_seq();
            if let Some(prev) = self.tabs.iter_mut().find(|t| t.id == prev_id) {
                if matches!(prev.lifecycle, TabLifecycle::Active) {
                    prev.lifecycle = TabLifecycle::Warm { last_active: now };
                    prev.last_used_seq = seq;
                }
            }
        }

        let seq = self.bump_seq();
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        let woke_from_hibernation = matches!(tab.lifecycle, TabLifecycle::Hibernated { .. });
        if let TabLifecycle::Hibernated { snapshot } = &tab.lifecycle {
            tab.url = snapshot.url.clone();
            if tab.title.is_empty() {
                tab.title = snapshot.title.clone();
            }
            tab.is_loading = true;
        }
        tab.lifecycle = TabLifecycle::Active;
        tab.last_used_seq = seq;
        self.active_tab_id = Some(id);

        Some(ActivateOutcome {
            previous_active,
            active_id: id,
            woke_from_hibernation,
            url: tab.url.clone(),
        })
    }

    /// Closes a tab. Pinned tabs return `CloseTabError::Pinned` unless `force == true`.
    pub fn close_tab(
        &mut self,
        id: TabId,
        force: bool,
        now: Instant,
    ) -> Result<CloseTabOutcome, CloseTabError> {
        let idx = self
            .tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or(CloseTabError::NotFound)?;

        if self.tabs[idx].pinned && !force {
            return Err(CloseTabError::Pinned);
        }

        self.tabs.remove(idx);
        let was_active = self.active_tab_id == Some(id);

        let new_active = if was_active {
            self.active_tab_id = None;
            if self.tabs.is_empty() {
                None
            } else {
                let next_idx = idx.min(self.tabs.len() - 1);
                let next_id = self.tabs[next_idx].id;
                let outcome = self.activate_tab(next_id, now);
                outcome.map(|o| (o.active_id, o.woke_from_hibernation))
            }
        } else {
            None
        };

        Ok(CloseTabOutcome {
            closed_id: id,
            was_active,
            new_active,
        })
    }

    pub fn toggle_pin(&mut self, id: TabId) -> Option<bool> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        tab.pinned = !tab.pinned;
        Some(tab.pinned)
    }

    /// Hibernates a specific warm tab. Active or pinned tabs cannot be hibernated directly.
    pub fn hibernate_tab(&mut self, id: TabId) -> Result<bool, HibernateError> {
        let tab = self
            .tabs
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(HibernateError::NotFound)?;

        if matches!(tab.lifecycle, TabLifecycle::Active) || self.active_tab_id == Some(id) {
            return Err(HibernateError::IsActive);
        }
        if tab.pinned {
            return Err(HibernateError::IsPinned);
        }
        if matches!(tab.lifecycle, TabLifecycle::Hibernated { .. }) {
            return Ok(false);
        }

        tab.is_loading = false;
        tab.lifecycle = TabLifecycle::Hibernated {
            snapshot: TabSnapshot {
                url: tab.url.clone(),
                title: tab.title.clone(),
                scroll_y: 0.0,
            },
        };
        Ok(true)
    }

    /// Hibernates all warm tabs except pinned tabs and whitelisted domains.
    pub fn hibernate_inactive(&mut self, whitelist: &[String]) -> Vec<TabId> {
        let mut hibernated = Vec::new();
        for tab in &mut self.tabs {
            if tab.pinned || is_url_whitelisted(&tab.url, whitelist) {
                continue;
            }
            if matches!(tab.lifecycle, TabLifecycle::Warm { .. }) {
                tab.is_loading = false;
                tab.lifecycle = TabLifecycle::Hibernated {
                    snapshot: TabSnapshot {
                        url: tab.url.clone(),
                        title: tab.title.clone(),
                        scroll_y: 0.0,
                    },
                };
                hibernated.push(tab.id);
            }
        }
        hibernated
    }

    /// Applies the dual hibernation policy:
    /// 1. Idle timeout (`idle_timeout_secs`)
    /// 2. LRU cap (`max_warm_tabs`)
    ///
    /// Always respects `pinned` and `settings.hibernation_whitelist`.
    pub fn tick_hibernation(&mut self, now: Instant, settings: &ProfileSettings) -> Vec<TabId> {
        let mut hibernated = Vec::new();
        let whitelist = &settings.hibernation_whitelist;

        // Pass 1: Idle timeout
        for tab in &mut self.tabs {
            if tab.pinned || is_url_whitelisted(&tab.url, whitelist) {
                continue;
            }
            if let TabLifecycle::Warm { last_active } = tab.lifecycle {
                if now.saturating_duration_since(last_active).as_secs() >= settings.idle_timeout_secs
                {
                    tab.is_loading = false;
                    tab.lifecycle = TabLifecycle::Hibernated {
                        snapshot: TabSnapshot {
                            url: tab.url.clone(),
                            title: tab.title.clone(),
                            scroll_y: 0.0,
                        },
                    };
                    hibernated.push(tab.id);
                }
            }
        }

        // Pass 2: LRU eviction for excess warm tabs
        let total_warm = self
            .tabs
            .iter()
            .filter(|t| matches!(t.lifecycle, TabLifecycle::Warm { .. }))
            .count();

        if total_warm > settings.max_warm_tabs {
            let mut candidates: Vec<(TabId, Instant, u64)> = self
                .tabs
                .iter()
                .filter_map(|t| {
                    if t.pinned || is_url_whitelisted(&t.url, whitelist) {
                        return None;
                    }
                    match t.lifecycle {
                        TabLifecycle::Warm { last_active } => {
                            Some((t.id, last_active, t.last_used_seq))
                        }
                        _ => None,
                    }
                })
                .collect();

            candidates.sort_by_key(|&(_, last_active, seq)| (last_active, seq));

            let excess = total_warm - settings.max_warm_tabs;
            for (id, _, _) in candidates.into_iter().take(excess) {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    tab.is_loading = false;
                    tab.lifecycle = TabLifecycle::Hibernated {
                        snapshot: TabSnapshot {
                            url: tab.url.clone(),
                            title: tab.title.clone(),
                            scroll_y: 0.0,
                        },
                    };
                    hibernated.push(id);
                }
            }
        }

        hibernated
    }

    pub fn set_title(&mut self, id: TabId, title: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.title = title;
        }
    }

    pub fn set_url(&mut self, id: TabId, url: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.url = url;
        }
    }

    pub fn set_loading(&mut self, id: TabId, is_loading: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.is_loading = is_loading;
        }
    }

    pub fn set_navigation_state(&mut self, id: TabId, can_go_back: bool, can_go_forward: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.can_go_back = can_go_back;
            tab.can_go_forward = can_go_forward;
        }
    }

    pub fn set_bookmarked_for_url(&mut self, url: &str, bookmarked: bool) {
        for tab in &mut self.tabs {
            if tab.url == url {
                tab.is_bookmarked = bookmarked;
            }
        }
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut active = 0;
        let mut warm = 0;
        let mut hibernated = 0;
        for tab in &self.tabs {
            match tab.lifecycle {
                TabLifecycle::Active => active += 1,
                TabLifecycle::Warm { .. } => warm += 1,
                TabLifecycle::Hibernated { .. } => hibernated += 1,
            }
        }
        (active, warm, hibernated)
    }

    pub fn to_tab_views(&self, whitelist: &[String]) -> Vec<TabView> {
        self.tabs
            .iter()
            .map(|t| TabView {
                id: t.id,
                title: t.title.clone(),
                url: t.url.clone(),
                lifecycle: t.lifecycle.kind(),
                pinned: t.pinned,
                is_loading: t.is_loading,
                is_bookmarked: t.is_bookmarked,
                can_go_back: t.can_go_back,
                can_go_forward: t.can_go_forward,
                is_whitelisted: is_url_whitelisted(&t.url, whitelist),
            })
            .collect()
    }
}

pub fn normalize_domain(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    Some(trimmed)
}

pub fn is_url_whitelisted(url: &str, whitelist: &[String]) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };

    whitelist.iter().any(|entry| {
        let Some(domain) = normalize_domain(entry) else {
            return false;
        };
        host == domain || host.ends_with(&format!(".{domain}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timeout_hibernates_idle_warm_tabs() {
        let t0 = Instant::now();
        let mut mgr = TabManager::new();
        let t1 = mgr.create_tab("https://example.com".into(), "Example".into(), true, t0);
        let t2 = mgr.create_tab("https://rust-lang.org".into(), "Rust".into(), true, t0);

        // t1 is now Warm at t0, t2 is Active.
        let settings = ProfileSettings {
            idle_timeout_secs: 60,
            max_warm_tabs: 10,
            ..Default::default()
        };

        let early = mgr.tick_hibernation(t0 + Duration::from_secs(30), &settings);
        assert!(early.is_empty());

        let expired = mgr.tick_hibernation(t0 + Duration::from_secs(61), &settings);
        assert_eq!(expired, vec![t1]);
        assert_eq!(mgr.get(t1).unwrap().lifecycle.kind(), TabLifecycleKind::Hibernated);
        assert_eq!(mgr.get(t2).unwrap().lifecycle.kind(), TabLifecycleKind::Active);
    }

    #[test]
    fn lru_hibernates_excess_warm_tabs() {
        let t0 = Instant::now();
        let mut mgr = TabManager::new();
        let t1 = mgr.create_tab("https://one.com".into(), "One".into(), true, t0);
        let t2 = mgr.create_tab(
            "https://two.com".into(),
            "Two".into(),
            true,
            t0 + Duration::from_secs(1),
        );
        let t3 = mgr.create_tab(
            "https://three.com".into(),
            "Three".into(),
            true,
            t0 + Duration::from_secs(2),
        );
        let t4 = mgr.create_tab(
            "https://four.com".into(),
            "Four".into(),
            true,
            t0 + Duration::from_secs(3),
        );

        // Active: t4. Warm: t1 (oldest), t2, t3 (newest).
        let settings = ProfileSettings {
            idle_timeout_secs: 3600,
            max_warm_tabs: 1,
            ..Default::default()
        };

        let evicted = mgr.tick_hibernation(t0 + Duration::from_secs(5), &settings);
        assert_eq!(evicted, vec![t1, t2]);
        assert_eq!(mgr.get(t1).unwrap().lifecycle.kind(), TabLifecycleKind::Hibernated);
        assert_eq!(mgr.get(t2).unwrap().lifecycle.kind(), TabLifecycleKind::Hibernated);
        assert_eq!(mgr.get(t3).unwrap().lifecycle.kind(), TabLifecycleKind::Warm);
        assert_eq!(mgr.get(t4).unwrap().lifecycle.kind(), TabLifecycleKind::Active);
    }

    #[test]
    fn pinned_and_whitelisted_tabs_never_hibernate() {
        let t0 = Instant::now();
        let mut mgr = TabManager::new();
        let t_pinned = mgr.create_tab("https://pinned.com".into(), "Pinned".into(), true, t0);
        mgr.toggle_pin(t_pinned);

        let t_white = mgr.create_tab(
            "https://app.music.example".into(),
            "Music".into(),
            true,
            t0 + Duration::from_secs(1),
        );
        let t_normal = mgr.create_tab(
            "https://normal.com".into(),
            "Normal".into(),
            true,
            t0 + Duration::from_secs(2),
        );
        let _t_active = mgr.create_tab(
            "https://active.com".into(),
            "Active".into(),
            true,
            t0 + Duration::from_secs(3),
        );

        let settings = ProfileSettings {
            idle_timeout_secs: 10,
            max_warm_tabs: 0,
            hibernation_whitelist: vec!["music.example".into()],
            ..Default::default()
        };

        let evicted = mgr.tick_hibernation(t0 + Duration::from_secs(100), &settings);
        assert_eq!(evicted, vec![t_normal]);
        assert_eq!(
            mgr.get(t_pinned).unwrap().lifecycle.kind(),
            TabLifecycleKind::Warm
        );
        assert_eq!(
            mgr.get(t_white).unwrap().lifecycle.kind(),
            TabLifecycleKind::Warm
        );
        assert_eq!(
            mgr.get(t_normal).unwrap().lifecycle.kind(),
            TabLifecycleKind::Hibernated
        );

        // Pinned tab cannot be closed without force
        assert_eq!(
            mgr.close_tab(t_pinned, false, t0),
            Err(CloseTabError::Pinned)
        );
        assert!(mgr.close_tab(t_pinned, true, t0).is_ok());
    }

    #[test]
    fn lazy_session_restore_keeps_inactive_tabs_hibernated() {
        let t0 = Instant::now();
        let mut mgr = TabManager::new();
        let active = mgr.restore_session_tabs(
            vec![
                RestoredTabSpec {
                    url: "https://a.com".into(),
                    title: "A".into(),
                    pinned: true,
                    is_active: false,
                },
                RestoredTabSpec {
                    url: "https://b.com".into(),
                    title: "B".into(),
                    pinned: false,
                    is_active: true,
                },
                RestoredTabSpec {
                    url: "https://c.com".into(),
                    title: "C".into(),
                    pinned: false,
                    is_active: false,
                },
            ],
            t0,
        );

        let active_id = active.unwrap();
        assert_eq!(mgr.get(active_id).unwrap().url, "https://b.com");
        assert_eq!(mgr.counts(), (1, 0, 2));

        let woke = mgr.activate_tab(mgr.tabs()[0].id, t0).unwrap();
        assert!(woke.woke_from_hibernation);
        assert_eq!(mgr.counts(), (1, 1, 1));
    }
}
