(function () {
  "use strict";

  const SVG_NS = "http://www.w3.org/2000/svg";

  const ACCENT_PRESETS = [
    "#3b82f6",
    "#8b5cf6",
    "#ec4899",
    "#10b981",
    "#f59e0b",
    "#ef4444",
    "#06b6d4",
    "#6366f1",
  ];

  const THEME_DEFINITIONS = [
    { id: "vela_dark", attr: "vela-dark", label: "Vela Dark", preview: "#11161f" },
    { id: "vela_light", attr: "vela-light", label: "Vela Light", preview: "#f8fafc" },
    { id: "midnight", attr: "midnight", label: "Midnight", preview: "#080b16" },
    { id: "nord", attr: "nord", label: "Nord", preview: "#2e3440" },
  ];

  const SHORTCUT_DEFINITIONS = [
    { keys: "Ctrl+T", desc: "Nova aba" },
    { keys: "Ctrl+W", desc: "Fechar aba atual" },
    { keys: "Ctrl+L", desc: "Focar barra de endereço" },
    { keys: "Ctrl+R", desc: "Recarregar página" },
    { keys: "Ctrl+B", desc: "Recolher / expandir barra lateral" },
    { keys: "Ctrl+K", desc: "Abrir Command Palette" },
    { keys: "Ctrl+Shift+M", desc: "Perfis & Assistente de Importação" },
    { keys: "Ctrl+Shift+H", desc: "Hibernar abas inativas" },
    { keys: "Ctrl+Tab / Ctrl+Shift+Tab", desc: "Alternar entre abas" },
    { keys: "Escape", desc: "Fechar modal ou limpar foco" },
  ];

  const BROWSER_LABELS = {
    chrome: "Google Chrome",
    chromium: "Chromium",
    brave: "Brave",
    edge: "Microsoft Edge",
    firefox: "Mozilla Firefox",
  };

  const SEARCH_ENGINE_LABELS = {
    google: "Google",
    duck_duck_go: "DuckDuckGo",
    brave: "Brave Search",
    startpage: "Startpage",
  };

  const DEFAULT_HOME_SHORTCUTS = [
    { id: "google", title: "Google", url: "https://www.google.com" },
    { id: "github", title: "GitHub", url: "https://github.com" },
    { id: "youtube", title: "YouTube", url: "https://www.youtube.com" },
    { id: "wikipedia", title: "Wikipedia", url: "https://www.wikipedia.org" },
  ];

  const DEFAULT_SETTINGS = {
    theme: "vela_dark",
    accent_color: "#3b82f6",
    layout_mode: "vertical",
    sidebar_collapsed: false,
    idle_timeout_secs: 300,
    max_warm_tabs: 4,
    show_hibernated_badge: true,
    search_engine: "google",
    hibernation_whitelist: [],
    auto_check_updates: true,
    home_shortcuts: DEFAULT_HOME_SHORTCUTS.slice(),
  };

  const state = {
    snapshot: {
      active_profile: {
        id: "default",
        name: "Padrão",
        accent_color: "#3b82f6",
        theme: "vela_dark",
        is_active: true,
      },
      profiles: [],
      settings: Object.assign({}, DEFAULT_SETTINGS),
      tabs: [],
      active_tab_id: null,
      active_count: 0,
      warm_count: 0,
      hibernated_count: 0,
    },
    updateState: {
      status: "idle",
      current_version: "0.1.0",
    },
    homeEditor: {
      open: false,
      editingId: null,
    },
    lastHomeTabId: null,
    overlayStack: [],
    lastSentOverlayOpen: false,
    palette: {
      query: "",
      items: [],
      selectedIndex: 0,
    },
    profilesUi: {
      newProfileColor: ACCENT_PRESETS[0],
      detecting: false,
      detectedProfiles: null,
      selectedDetectedId: null,
      lastSummary: null,
      confirmDeleteId: null,
    },
  };

  const dom = {};

  function $(id) {
    return document.getElementById(id);
  }

  function isValidHexColor(value) {
    return typeof value === "string" && /^#[0-9a-fA-F]{3,8}$/.test(value.trim());
  }

  function themeToAttr(themeKind) {
    const found = THEME_DEFINITIONS.find((t) => t.id === themeKind);
    return found ? found.attr : "vela-dark";
  }

  function themeLabel(themeKind) {
    const found = THEME_DEFINITIONS.find((t) => t.id === themeKind);
    return found ? found.label : "Vela Dark";
  }

  function sendIpc(cmd) {
    try {
      if (window.ipc && typeof window.ipc.postMessage === "function") {
        window.ipc.postMessage(JSON.stringify(cmd));
      }
    } catch (err) {
      showToast("Erro ao comunicar com o núcleo IPC.", true);
    }
  }

  function createSvgIcon(name) {
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 16 16");
    svg.setAttribute("width", "16");
    svg.setAttribute("height", "16");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "1.5");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    svg.setAttribute("aria-hidden", "true");

    const addPath = (d, extra) => {
      const p = document.createElementNS(SVG_NS, "path");
      p.setAttribute("d", d);
      if (extra && extra.fill) p.setAttribute("fill", extra.fill);
      svg.appendChild(p);
    };

    const addRect = (x, y, w, h, rx) => {
      const r = document.createElementNS(SVG_NS, "rect");
      r.setAttribute("x", String(x));
      r.setAttribute("y", String(y));
      r.setAttribute("width", String(w));
      r.setAttribute("height", String(h));
      if (rx) r.setAttribute("rx", String(rx));
      svg.appendChild(r);
    };

    const addCircle = (cx, cy, r) => {
      const c = document.createElementNS(SVG_NS, "circle");
      c.setAttribute("cx", String(cx));
      c.setAttribute("cy", String(cy));
      c.setAttribute("r", String(r));
      svg.appendChild(c);
    };

    switch (name) {
      case "back":
        addPath("M10 3.5L5.5 8L10 12.5");
        break;
      case "forward":
        addPath("M6 3.5L10.5 8L6 12.5");
        break;
      case "reload":
        addPath("M13.5 8a5.5 5.5 0 1 1-1.4-3.67");
        addPath("M13.5 2.5v3h-3");
        break;
      case "sidebar":
        addRect(2, 2.5, 12, 11, 2);
        addPath("M6 2.5v11");
        break;
      case "lock":
        addRect(3.5, 7, 9, 6.5, 1.5);
        addPath("M5.5 7V5a2.5 2.5 0 0 1 5 0v2");
        break;
      case "unlock":
        addRect(3.5, 7, 9, 6.5, 1.5);
        addPath("M5.5 7V5a2.5 2.5 0 0 1 4.7-1.2");
        break;
      case "search":
        addCircle(7, 7, 4.25);
        addPath("M10.2 10.2L13.5 13.5");
        break;
      case "star":
        addPath("M8 2.2l1.8 3.65 4.02.58-2.91 2.84.69 4.01L8 11.38l-3.6 1.9.69-4.01-2.91-2.84 4.02-.58L8 2.2z");
        break;
      case "star-filled":
        addPath("M8 2.2l1.8 3.65 4.02.58-2.91 2.84.69 4.01L8 11.38l-3.6 1.9.69-4.01-2.91-2.84 4.02-.58L8 2.2z", {
          fill: "currentColor",
        });
        break;
      case "moon":
        addPath("M12.8 10.1A5.2 5.2 0 0 1 5.9 3.2a5.4 5.4 0 1 0 6.9 6.9z");
        break;
      case "layout-vertical":
        addRect(2, 2.5, 12, 11, 2);
        addPath("M6 2.5v11");
        addPath("M2 5.5h12");
        break;
      case "layout-horizontal":
        addRect(2, 2.5, 12, 11, 2);
        addPath("M2 6h12");
        break;
      case "command":
        addPath("M5.5 6.5V5a1.5 1.5 0 1 0-1.5 1.5h8a1.5 1.5 0 1 0-1.5-1.5v6a1.5 1.5 0 1 0 1.5-1.5H4a1.5 1.5 0 1 0 1.5 1.5z");
        break;
      case "settings":
        addCircle(8, 8, 2.2);
        addPath("M8 2v1.6M8 12.4V14M2 8h1.6M12.4 8H14M3.75 3.75l1.15 1.15M11.1 11.1l1.15 1.15M12.25 3.75L11.1 4.9M4.9 11.1L3.75 12.25");
        break;
      case "plus":
        addPath("M8 3v10M3 8h10");
        break;
      case "pin":
        addPath("M5.5 2.5h5l-.8 4 1.8 2v1H4.5v-1l1.8-2-.8-4z");
        addPath("M8 9.5v4");
        break;
      case "close":
        addPath("M4 4l8 8M12 4l-8 8");
        break;
      case "globe":
        addCircle(8, 8, 5.5);
        addPath("M2.7 8h10.6M8 2.5c1.8 1.9 1.8 9.1 0 11M8 2.5c-1.8 1.9-1.8 9.1 0 11");
        break;
      case "bookmark":
        addPath("M4.2 2.5h7.6v11L8 10.7 4.2 13.5V2.5z");
        break;
      case "history":
        addPath("M3 8a5 5 0 1 0 1.5-3.5L3 6");
        addPath("M3 3.5V6h2.5");
        addPath("M8 5.2V8l2 1.2");
        break;
      case "spinner":
        addPath("M13.5 8A5.5 5.5 0 1 1 8 2.5");
        break;
      default:
        addCircle(8, 8, 4);
    }

    return svg;
  }

  function setButtonIcon(el, iconName) {
    if (!el) return;
    el.replaceChildren(createSvgIcon(iconName));
  }

  /* =========================================================================
   * Gerenciador de Overlays (Airspace Problem)
   * Mantém pilha de overlays abertos: 0 -> 1 envia open: true, 1 -> 0 envia open: false.
   * ========================================================================= */
  function syncOverlayIpc() {
    const shouldBeOpen = state.overlayStack.length > 0;
    if (shouldBeOpen !== state.lastSentOverlayOpen) {
      state.lastSentOverlayOpen = shouldBeOpen;
      sendIpc({ type: "set_overlay_open", open: shouldBeOpen });
    }
  }

  function getModalElement(name) {
    if (name === "command-palette") return dom.modalPalette;
    if (name === "profiles") return dom.modalProfiles;
    if (name === "settings") return dom.modalSettings;
    return null;
  }

  function isOverlayOpen(name) {
    return state.overlayStack.includes(name);
  }

  function openOverlay(name) {
    const modal = getModalElement(name);
    if (!modal) return;

    // Adiciona o novo overlay antes de remover outros para evitar piscar open: false -> true
    if (!isOverlayOpen(name)) {
      state.overlayStack.push(name);
    }

    for (const other of ["command-palette", "profiles", "settings"]) {
      if (other !== name && isOverlayOpen(other)) {
        closeOverlayInternal(other);
      }
    }

    modal.classList.remove("is-hidden");
    syncOverlayIpc();

    if (name === "command-palette") {
      state.palette.query = "";
      state.palette.selectedIndex = 0;
      dom.paletteInput.value = "";
      sendIpc({ type: "search", query: "" });
      requestAnimationFrame(() => dom.paletteInput.focus());
    } else if (name === "profiles") {
      renderProfilesModal();
    } else if (name === "settings") {
      renderSettingsModal();
    }
  }

  function closeOverlayInternal(name) {
    const idx = state.overlayStack.indexOf(name);
    if (idx !== -1) {
      state.overlayStack.splice(idx, 1);
    }
    const modal = getModalElement(name);
    if (modal) {
      modal.classList.add("is-hidden");
    }
  }

  function closeOverlay(name) {
    if (name === "profiles") {
      state.profilesUi.confirmDeleteId = null;
    }
    closeOverlayInternal(name);
    syncOverlayIpc();
  }

  function toggleOverlay(name) {
    if (isOverlayOpen(name)) {
      closeOverlay(name);
    } else {
      openOverlay(name);
    }
  }

  function closeTopOverlay() {
    if (state.overlayStack.length === 0) return false;
    const top = state.overlayStack[state.overlayStack.length - 1];
    closeOverlay(top);
    return true;
  }

  /* =========================================================================
   * Helpers de Configurações & Estado
   * ========================================================================= */
  function getActiveTab() {
    const id = state.snapshot.active_tab_id;
    if (id == null) return null;
    return state.snapshot.tabs.find((t) => t.id === id) || null;
  }

  function buildUpdatedSettings(patch) {
    const cur = state.snapshot.settings || DEFAULT_SETTINGS;
    return {
      theme: patch.theme !== undefined ? patch.theme : cur.theme,
      accent_color: patch.accent_color !== undefined ? patch.accent_color : cur.accent_color,
      layout_mode: patch.layout_mode !== undefined ? patch.layout_mode : cur.layout_mode,
      sidebar_collapsed:
        patch.sidebar_collapsed !== undefined ? patch.sidebar_collapsed : cur.sidebar_collapsed,
      idle_timeout_secs:
        patch.idle_timeout_secs !== undefined ? patch.idle_timeout_secs : cur.idle_timeout_secs,
      max_warm_tabs: patch.max_warm_tabs !== undefined ? patch.max_warm_tabs : cur.max_warm_tabs,
      show_hibernated_badge:
        patch.show_hibernated_badge !== undefined
          ? patch.show_hibernated_badge
          : cur.show_hibernated_badge,
      search_engine: patch.search_engine !== undefined ? patch.search_engine : cur.search_engine,
      hibernation_whitelist:
        patch.hibernation_whitelist !== undefined
          ? patch.hibernation_whitelist.slice()
          : (cur.hibernation_whitelist || []).slice(),
      auto_check_updates:
        patch.auto_check_updates !== undefined
          ? patch.auto_check_updates
          : cur.auto_check_updates !== false,
      home_shortcuts:
        patch.home_shortcuts !== undefined
          ? patch.home_shortcuts.slice()
          : (cur.home_shortcuts || DEFAULT_HOME_SHORTCUTS).slice(),
    };
  }

  function updateSettings(patch) {
    const next = buildUpdatedSettings(patch);
    state.snapshot.settings = next;
    applyAppearance();
    sendIpc({ type: "update_settings", settings: next });
  }

  function applyAppearance() {
    const settings = state.snapshot.settings || DEFAULT_SETTINGS;
    const profile = state.snapshot.active_profile;
    const themeKind = settings.theme || (profile && profile.theme) || "vela_dark";
    const accent = isValidHexColor(settings.accent_color)
      ? settings.accent_color
      : profile && isValidHexColor(profile.accent_color)
      ? profile.accent_color
      : "#3b82f6";

    document.documentElement.setAttribute("data-theme", themeToAttr(themeKind));
    document.documentElement.style.setProperty("--accent", accent);

    const layoutMode = settings.layout_mode === "horizontal" ? "horizontal" : "vertical";
    document.body.setAttribute("data-layout", layoutMode);
    document.body.classList.toggle("sidebar-collapsed", Boolean(settings.sidebar_collapsed));

    setButtonIcon(
      dom.btnToggleLayout,
      layoutMode === "vertical" ? "layout-horizontal" : "layout-vertical"
    );
    dom.btnToggleLayout.title =
      layoutMode === "vertical"
        ? "Mudar para layout Horizontal (abas no topo)"
        : "Mudar para layout Vertical (barra lateral)";

    if (dom.profilePillDot) {
      dom.profilePillDot.style.backgroundColor = accent;
    }
    if (dom.profilePillName && profile) {
      dom.profilePillName.textContent = profile.name || "Padrão";
    }
  }

  /* =========================================================================
   * Renderização de Toolbar & Abas
   * ========================================================================= */
  function isHomeTabUrl(url) {
    if (typeof url !== "string") return false;
    const clean = url.trim();
    return (
      clean === "vela://home" ||
      clean === "vela://home/" ||
      clean === "vela://newtab" ||
      clean === "vela://newtab/"
    );
  }

  function renderToolbar() {
    const activeTab = getActiveTab();
    const settings = state.snapshot.settings || DEFAULT_SETTINGS;
    const engineName = SEARCH_ENGINE_LABELS[settings.search_engine] || "Google";
    dom.omniboxInput.placeholder =
      "Pesquisar no " + engineName + " ou digitar endereço…";

    dom.btnBack.disabled = !activeTab || !activeTab.can_go_back;
    dom.btnForward.disabled = !activeTab || !activeTab.can_go_forward;
    dom.btnReload.disabled = !activeTab;
    dom.btnReload.classList.toggle("is-spinning", Boolean(activeTab && activeTab.is_loading));

    if (activeTab) {
      const url = activeTab.url || "";
      if (document.activeElement !== dom.omniboxInput) {
        dom.omniboxInput.value = isHomeTabUrl(url) ? "" : url;
      }
      dom.btnBookmark.disabled = isHomeTabUrl(url);
      dom.btnBookmark.classList.toggle("is-bookmarked", Boolean(activeTab.is_bookmarked));
      setButtonIcon(dom.btnBookmark, activeTab.is_bookmarked ? "star-filled" : "star");

      dom.omniboxSecurity.classList.remove("is-secure", "is-insecure");
      if (url.startsWith("https://")) {
        dom.omniboxSecurity.classList.add("is-secure");
        setButtonIcon(dom.omniboxSecurity, "lock");
        dom.omniboxSecurity.title = "Conexão segura (HTTPS)";
      } else if (url.startsWith("http://")) {
        dom.omniboxSecurity.classList.add("is-insecure");
        setButtonIcon(dom.omniboxSecurity, "unlock");
        dom.omniboxSecurity.title = "Conexão não criptografada (HTTP)";
      } else {
        setButtonIcon(dom.omniboxSecurity, "search");
        dom.omniboxSecurity.title = "Pesquisa ou endereço";
      }
    } else {
      if (document.activeElement !== dom.omniboxInput) {
        dom.omniboxInput.value = "";
      }
      dom.btnBookmark.disabled = true;
      dom.btnBookmark.classList.remove("is-bookmarked");
      setButtonIcon(dom.btnBookmark, "star");
      dom.omniboxSecurity.classList.remove("is-secure", "is-insecure");
      setButtonIcon(dom.omniboxSecurity, "search");
      dom.omniboxSecurity.title = "Pesquisa ou endereço";
    }
  }

  function createTabElement(tab, isPinnedTile) {
    const settings = state.snapshot.settings || DEFAULT_SETTINGS;
    const isActive = tab.id === state.snapshot.active_tab_id || tab.lifecycle === "active";
    const isWarm = tab.lifecycle === "warm";
    const isHibernated = tab.lifecycle === "hibernated";

    const item = document.createElement("div");
    item.className = "tab-item";
    item.setAttribute("role", "tab");
    item.setAttribute("aria-selected", isActive ? "true" : "false");
    if (isPinnedTile) item.classList.add("is-pinned-tile");
    if (tab.pinned) item.classList.add("is-pinned");
    if (isActive) item.classList.add("is-active");
    else if (isWarm) item.classList.add("is-warm");
    else if (isHibernated) item.classList.add("is-hibernated");

    const titleText = (tab.title && tab.title.trim()) || tab.url || "Nova Aba";
    if (isHibernated) {
      item.title = isPinnedTile
        ? titleText + " — Hibernada — economizando RAM"
        : "Hibernada — economizando RAM";
    } else {
      item.title = titleText;
    }

    const iconSlot = document.createElement("span");
    iconSlot.className = "tab-favicon";
    if (tab.is_loading) {
      iconSlot.classList.add("is-loading");
      iconSlot.appendChild(createSvgIcon("spinner"));
    } else {
      iconSlot.appendChild(createSvgIcon("globe"));
    }
    item.appendChild(iconSlot);

    if (!isPinnedTile) {
      const titleEl = document.createElement("span");
      titleEl.className = "tab-title";
      titleEl.textContent = titleText;
      item.appendChild(titleEl);

      if (isHibernated && settings.show_hibernated_badge !== false) {
        const badge = document.createElement("span");
        badge.className = "tab-hibernate-badge";
        badge.textContent = "☾";
        badge.title = "Hibernada — economizando RAM";
        item.appendChild(badge);
      } else if (isWarm) {
        const dot = document.createElement("span");
        dot.className = "tab-warm-dot";
        dot.title = "Aba Warm em memória";
        item.appendChild(dot);
      }

      const actions = document.createElement("div");
      actions.className = "tab-actions";

      const pinBtn = document.createElement("button");
      pinBtn.type = "button";
      pinBtn.className = "tab-action-btn";
      pinBtn.title = tab.pinned ? "Desfixar aba" : "Fixar aba";
      pinBtn.setAttribute("aria-label", pinBtn.title);
      pinBtn.appendChild(createSvgIcon("pin"));
      pinBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        sendIpc({ type: "toggle_pin", id: tab.id });
      });
      actions.appendChild(pinBtn);

      if (!isActive && !isHibernated) {
        const hibBtn = document.createElement("button");
        hibBtn.type = "button";
        hibBtn.className = "tab-action-btn";
        hibBtn.title = "Hibernar aba agora";
        hibBtn.setAttribute("aria-label", hibBtn.title);
        hibBtn.appendChild(createSvgIcon("moon"));
        hibBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          sendIpc({ type: "hibernate_tab", id: tab.id });
        });
        actions.appendChild(hibBtn);
      }

      const closeBtn = document.createElement("button");
      closeBtn.type = "button";
      closeBtn.className = "tab-action-btn is-close";
      closeBtn.title = "Fechar aba";
      closeBtn.setAttribute("aria-label", "Fechar aba");
      closeBtn.appendChild(createSvgIcon("close"));
      closeBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        sendIpc({ type: "close_tab", id: tab.id });
      });
      actions.appendChild(closeBtn);

      item.appendChild(actions);
    } else {
      if (isHibernated && settings.show_hibernated_badge !== false) {
        const badge = document.createElement("span");
        badge.className = "tab-hibernate-badge";
        badge.textContent = "☾";
        item.appendChild(badge);
      }
    }

    item.addEventListener("click", () => {
      sendIpc({ type: "activate_tab", id: tab.id });
    });

    item.addEventListener("auxclick", (e) => {
      if (e.button === 1) {
        e.preventDefault();
        sendIpc({ type: "close_tab", id: tab.id });
      }
    });

    if (isPinnedTile) {
      item.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        sendIpc({ type: "toggle_pin", id: tab.id });
      });
    }

    return item;
  }

  function renderTabs() {
    const tabs = state.snapshot.tabs || [];
    const pinnedTabs = tabs.filter((t) => t.pinned);
    const normalTabs = tabs.filter((t) => !t.pinned);

    // Sidebar Vertical
    dom.sidebarPinnedSection.classList.toggle("is-hidden", pinnedTabs.length === 0);
    const pinnedFrag = document.createDocumentFragment();
    for (const tab of pinnedTabs) {
      pinnedFrag.appendChild(createTabElement(tab, true));
    }
    dom.sidebarPinnedGrid.replaceChildren(pinnedFrag);

    const normalFrag = document.createDocumentFragment();
    for (const tab of normalTabs) {
      normalFrag.appendChild(createTabElement(tab, false));
    }
    dom.sidebarTabsList.replaceChildren(normalFrag);

    // Top Tabbar Horizontal
    const topPinnedFrag = document.createDocumentFragment();
    for (const tab of pinnedTabs) {
      topPinnedFrag.appendChild(createTabElement(tab, true));
    }
    dom.topTabsPinned.replaceChildren(topPinnedFrag);

    const topNormalFrag = document.createDocumentFragment();
    for (const tab of normalTabs) {
      topNormalFrag.appendChild(createTabElement(tab, false));
    }
    dom.topTabsList.replaceChildren(topNormalFrag);

    // Contadores "X hibernadas · Y ativas/warm"
    const hibernatedCount = Number(state.snapshot.hibernated_count || 0);
    const activeWarmCount =
      Number(state.snapshot.active_count || 0) + Number(state.snapshot.warm_count || 0);
    dom.sidebarTabStats.textContent =
      hibernatedCount + " hibernadas · " + activeWarmCount + " ativas/warm";
    dom.topTabStats.textContent = hibernatedCount + " ☾ · " + activeWarmCount;

    // Estado vazio se não há abas abertas
    dom.contentEmptyState.classList.toggle("is-hidden", tabs.length > 0);
  }

  function openHomeShortcutEditor(shortcut) {
    state.homeEditor.open = true;
    state.homeEditor.editingId = shortcut ? shortcut.id : null;
    if (dom.homeShortcutEditor) {
      dom.homeShortcutEditor.classList.remove("is-hidden");
    }
    if (dom.homeShortcutTitle) {
      dom.homeShortcutTitle.value = shortcut ? shortcut.title : "";
      dom.homeShortcutTitle.focus();
    }
    if (dom.homeShortcutUrl) {
      dom.homeShortcutUrl.value = shortcut ? shortcut.url : "";
    }
  }

  function closeHomeShortcutEditor() {
    state.homeEditor.open = false;
    state.homeEditor.editingId = null;
    if (dom.homeShortcutEditor) {
      dom.homeShortcutEditor.classList.add("is-hidden");
    }
    if (dom.homeShortcutTitle) dom.homeShortcutTitle.value = "";
    if (dom.homeShortcutUrl) dom.homeShortcutUrl.value = "";
  }

  function extractHostLabel(rawUrl) {
    try {
      return new URL(rawUrl).hostname.replace(/^www\./, "");
    } catch (_) {
      return rawUrl;
    }
  }

  function renderHomeView() {
    if (!dom.homeView) return;
    const activeTab = getActiveTab();
    const showHome = Boolean(activeTab && isHomeTabUrl(activeTab.url));
    dom.homeView.classList.toggle("is-hidden", !showHome);

    if (!showHome) {
      state.lastHomeTabId = null;
      return;
    }

    const settings = state.snapshot.settings || DEFAULT_SETTINGS;
    const engineName = SEARCH_ENGINE_LABELS[settings.search_engine] || "Google";
    if (dom.homeEngineBadge) {
      dom.homeEngineBadge.textContent = engineName;
    }
    if (dom.homeSearchInput) {
      dom.homeSearchInput.placeholder =
        "Pesquisar no " + engineName + " ou digitar endereço…";
    }

    if (dom.homeShortcutEditor) {
      dom.homeShortcutEditor.classList.toggle("is-hidden", !state.homeEditor.open);
    }

    const shortcuts = Array.isArray(settings.home_shortcuts)
      ? settings.home_shortcuts
      : DEFAULT_HOME_SHORTCUTS;

    if (dom.homeShortcutsGrid) {
      const frag = document.createDocumentFragment();
      for (let i = 0; i < shortcuts.length; i++) {
        const sc = shortcuts[i];
        const card = document.createElement("div");
        card.className = "home-shortcut-card";
        card.setAttribute("role", "button");
        card.setAttribute("tabindex", "0");
        card.title = sc.title + " — " + sc.url;

        const avatar = document.createElement("div");
        avatar.className = "home-shortcut-avatar";
        avatar.style.backgroundColor = ACCENT_PRESETS[i % ACCENT_PRESETS.length];
        avatar.textContent = (sc.title || "?").trim().charAt(0).toUpperCase() || "?";
        card.appendChild(avatar);

        const meta = document.createElement("div");
        meta.className = "home-shortcut-meta";

        const titleEl = document.createElement("div");
        titleEl.className = "home-shortcut-title";
        titleEl.textContent = sc.title;
        meta.appendChild(titleEl);

        const domainEl = document.createElement("div");
        domainEl.className = "home-shortcut-domain";
        domainEl.textContent = extractHostLabel(sc.url);
        meta.appendChild(domainEl);

        card.appendChild(meta);

        const actions = document.createElement("div");
        actions.className = "home-shortcut-actions";

        const editBtn = document.createElement("button");
        editBtn.type = "button";
        editBtn.className = "home-shortcut-action-btn";
        editBtn.title = "Editar atalho";
        editBtn.textContent = "✎";
        editBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          openHomeShortcutEditor(sc);
        });
        actions.appendChild(editBtn);

        const delBtn = document.createElement("button");
        delBtn.type = "button";
        delBtn.className = "home-shortcut-action-btn is-remove";
        delBtn.title = "Remover atalho";
        delBtn.textContent = "×";
        delBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          sendIpc({ type: "remove_home_shortcut", id: sc.id });
        });
        actions.appendChild(delBtn);

        card.appendChild(actions);

        card.addEventListener("click", () => {
          sendIpc({ type: "navigate", url_or_query: sc.url });
        });
        card.addEventListener("keydown", (e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            sendIpc({ type: "navigate", url_or_query: sc.url });
          }
        });

        frag.appendChild(card);
      }
      dom.homeShortcutsGrid.replaceChildren(frag);
    }

    if (
      activeTab &&
      state.lastHomeTabId !== activeTab.id &&
      state.overlayStack.length === 0 &&
      document.activeElement !== dom.omniboxInput &&
      !state.homeEditor.open
    ) {
      state.lastHomeTabId = activeTab.id;
      if (dom.homeSearchInput) {
        dom.homeSearchInput.focus();
      }
    }
  }

  function renderShell() {
    applyAppearance();
    renderToolbar();
    renderTabs();
    renderHomeView();

    if (isOverlayOpen("profiles")) {
      renderProfilesModal();
    }
    if (isOverlayOpen("settings")) {
      renderSettingsModal();
    }
  }

  /* =========================================================================
   * Modal 1: Command Palette (Ctrl+K)
   * ========================================================================= */
  function renderPaletteResults() {
    const items = state.palette.items || [];
    const query = (state.palette.query || "").trim();
    const container = dom.paletteResults;
    const flat = [];

    const sections = [
      { kind: "open_tab", label: "Abas Abertas" },
      { kind: "bookmark", label: "Favoritos" },
      { kind: "history", label: "Histórico" },
    ];

    const frag = document.createDocumentFragment();

    for (const sec of sections) {
      const group = items.filter((item) => item.kind === sec.kind);
      if (group.length === 0) continue;

      const heading = document.createElement("div");
      heading.className = "palette-section-title";
      heading.textContent = sec.label;
      frag.appendChild(heading);

      for (const item of group) {
        const index = flat.length;
        flat.push({ type: "item", item });

        const row = document.createElement("div");
        row.className = "palette-item";
        row.setAttribute("role", "option");
        if (index === state.palette.selectedIndex) {
          row.classList.add("is-selected");
          row.setAttribute("aria-selected", "true");
        } else {
          row.setAttribute("aria-selected", "false");
        }

        const iconWrap = document.createElement("span");
        iconWrap.className = "palette-item-icon";
        if (item.kind === "open_tab") iconWrap.appendChild(createSvgIcon("globe"));
        else if (item.kind === "bookmark") iconWrap.appendChild(createSvgIcon("bookmark"));
        else iconWrap.appendChild(createSvgIcon("history"));
        row.appendChild(iconWrap);

        const textWrap = document.createElement("div");
        textWrap.className = "palette-item-text";

        const titleEl = document.createElement("div");
        titleEl.className = "palette-item-title";
        titleEl.textContent = item.title || item.url || "Sem título";
        textWrap.appendChild(titleEl);

        if (item.url) {
          const urlEl = document.createElement("div");
          urlEl.className = "palette-item-url";
          urlEl.textContent = item.url;
          textWrap.appendChild(urlEl);
        }
        row.appendChild(textWrap);

        if (item.kind === "open_tab") {
          const badge = document.createElement("span");
          badge.className = "palette-item-badge";
          if (item.lifecycle === "hibernated") badge.textContent = "☾ Hibernada";
          else if (item.lifecycle === "warm") badge.textContent = "Warm";
          else badge.textContent = "Ativa";
          row.appendChild(badge);
        }

        row.addEventListener("mouseenter", () => {
          state.palette.selectedIndex = index;
          updatePaletteSelection();
        });
        row.addEventListener("click", (e) => {
          activatePaletteEntry(flat[index], e.ctrlKey || e.metaKey);
        });

        frag.appendChild(row);
      }
    }

    if (flat.length === 0 && query.length > 0) {
      flat.push({ type: "navigate", query });
      const fallback = document.createElement("div");
      fallback.className = "palette-item is-selected";
      fallback.setAttribute("role", "option");
      fallback.setAttribute("aria-selected", "true");

      const iconWrap = document.createElement("span");
      iconWrap.className = "palette-item-icon";
      iconWrap.appendChild(createSvgIcon("search"));
      fallback.appendChild(iconWrap);

      const textWrap = document.createElement("div");
      textWrap.className = "palette-item-text";
      const titleEl = document.createElement("div");
      titleEl.className = "palette-item-title";
      titleEl.textContent = "Navegar ou pesquisar por \"" + query + "\"";
      textWrap.appendChild(titleEl);
      fallback.appendChild(textWrap);

      fallback.addEventListener("click", (e) => {
        activatePaletteEntry(flat[0], e.ctrlKey || e.metaKey);
      });
      frag.appendChild(fallback);
    } else if (flat.length === 0) {
      const empty = document.createElement("div");
      empty.className = "palette-empty";
      empty.textContent = "Nenhum item encontrado. Digite uma URL ou termo para pesquisar.";
      frag.appendChild(empty);
    }

    state.palette.flatEntries = flat;
    if (state.palette.selectedIndex >= flat.length) {
      state.palette.selectedIndex = Math.max(0, flat.length - 1);
    }

    container.replaceChildren(frag);
  }

  function updatePaletteSelection() {
    const rows = dom.paletteResults.querySelectorAll(".palette-item");
    rows.forEach((row, idx) => {
      const selected = idx === state.palette.selectedIndex;
      row.classList.toggle("is-selected", selected);
      row.setAttribute("aria-selected", selected ? "true" : "false");
      if (selected) {
        row.scrollIntoView({ block: "nearest" });
      }
    });
  }

  function activatePaletteEntry(entry, forceNewTab) {
    if (!entry) return;
    closeOverlay("command-palette");
    if (entry.type === "navigate") {
      if (forceNewTab || !state.snapshot.active_tab_id) {
        sendIpc({ type: "new_tab", url: entry.query });
      } else {
        sendIpc({ type: "navigate", url_or_query: entry.query });
      }
      return;
    }

    const item = entry.item;
    if (item.kind === "open_tab" && item.tab_id != null) {
      sendIpc({ type: "activate_tab", id: item.tab_id });
    } else if (item.url) {
      if (forceNewTab || !state.snapshot.active_tab_id) {
        sendIpc({ type: "new_tab", url: item.url });
      } else {
        sendIpc({ type: "navigate", url_or_query: item.url });
      }
    }
  }

  /* =========================================================================
   * Modal 2: Gerenciador de Perfis & Assistente de Importação
   * ========================================================================= */
  function renderProfileColorSwatches(container, selectedColor, onSelect) {
    const frag = document.createDocumentFragment();
    for (const hex of ACCENT_PRESETS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "swatch-btn";
      if (hex.toLowerCase() === (selectedColor || "").toLowerCase()) {
        btn.classList.add("is-selected");
      }
      btn.style.backgroundColor = hex;
      btn.title = hex;
      btn.setAttribute("aria-label", "Cor " + hex);
      btn.addEventListener("click", () => onSelect(hex));
      frag.appendChild(btn);
    }
    container.replaceChildren(frag);
  }

  function renderProfilesModal() {
    const profiles = state.snapshot.profiles || [];
    const listFrag = document.createDocumentFragment();

    for (const profile of profiles) {
      const card = document.createElement("div");
      card.className = "profile-card";
      if (profile.is_active) card.classList.add("is-active");

      const meta = document.createElement("div");
      meta.className = "profile-card-meta";

      const dot = document.createElement("span");
      dot.className = "profile-dot";
      dot.style.backgroundColor = isValidHexColor(profile.accent_color)
        ? profile.accent_color
        : "#3b82f6";
      meta.appendChild(dot);

      const info = document.createElement("div");
      info.className = "profile-card-info";

      const nameEl = document.createElement("div");
      nameEl.className = "profile-card-name";
      nameEl.textContent = profile.name;
      info.appendChild(nameEl);

      const subEl = document.createElement("div");
      subEl.className = "profile-card-sub";
      subEl.textContent = "Tema: " + themeLabel(profile.theme);
      info.appendChild(subEl);

      meta.appendChild(info);
      card.appendChild(meta);

      const actions = document.createElement("div");
      actions.className = "profile-card-actions";

      if (profile.is_active) {
        const activePill = document.createElement("span");
        activePill.className = "badge-pill is-accent";
        activePill.textContent = "Ativo";
        actions.appendChild(activePill);
      } else {
        const switchBtn = document.createElement("button");
        switchBtn.type = "button";
        switchBtn.className = "btn-secondary";
        switchBtn.textContent = "Usar";
        switchBtn.addEventListener("click", () => {
          sendIpc({ type: "switch_profile", id: profile.id });
        });
        actions.appendChild(switchBtn);
      }

      if (profiles.length > 1 && !profile.is_active) {
        const delBtn = document.createElement("button");
        delBtn.type = "button";
        delBtn.className = "btn-danger-ghost";
        if (state.profilesUi.confirmDeleteId === profile.id) {
          delBtn.textContent = "Confirmar?";
          delBtn.addEventListener("click", () => {
            state.profilesUi.confirmDeleteId = null;
            sendIpc({ type: "delete_profile", id: profile.id });
          });
        } else {
          delBtn.textContent = "Excluir";
          delBtn.addEventListener("click", () => {
            state.profilesUi.confirmDeleteId = profile.id;
            renderProfilesModal();
          });
        }
        actions.appendChild(delBtn);
      }

      card.appendChild(actions);
      listFrag.appendChild(card);
    }

    dom.profilesList.replaceChildren(listFrag);

    renderProfileColorSwatches(
      dom.newProfileSwatches,
      state.profilesUi.newProfileColor,
      (hex) => {
        state.profilesUi.newProfileColor = hex;
        renderProfilesModal();
      }
    );

    renderExternalProfilesSection();
  }

  function renderExternalProfilesSection() {
    const detected = state.profilesUi.detectedProfiles;
    dom.btnDetectProfiles.disabled = state.profilesUi.detecting;
    dom.btnDetectProfiles.textContent = state.profilesUi.detecting
      ? "Detectando…"
      : "Detectar perfis do Chrome / Firefox";

    if (detected === null) {
      dom.externalProfilesStatus.classList.remove("is-hidden");
      dom.externalProfilesStatus.textContent =
        "Clique em \"Detectar perfis do Chrome / Firefox\" para localizar perfis do Chrome, Chromium, Brave, Edge ou Firefox.";
      dom.externalProfilesList.replaceChildren();
      dom.importOptionsCard.classList.add("is-hidden");
    } else if (detected.length === 0) {
      dom.externalProfilesStatus.classList.remove("is-hidden");
      dom.externalProfilesStatus.textContent =
        "Nenhum perfil do Chrome, Chromium, Brave, Edge ou Firefox foi encontrado neste sistema.";
      dom.externalProfilesList.replaceChildren();
      dom.importOptionsCard.classList.add("is-hidden");
    } else {
      dom.externalProfilesStatus.classList.add("is-hidden");
      const frag = document.createDocumentFragment();
      for (const ext of detected) {
        const card = document.createElement("div");
        card.className = "external-profile-card";
        if (state.profilesUi.selectedDetectedId === ext.id) {
          card.classList.add("is-selected");
        }

        const meta = document.createElement("div");
        meta.className = "external-profile-meta";

        const dot = document.createElement("span");
        dot.className = "profile-dot";
        dot.style.backgroundColor = isValidHexColor(ext.accent_color)
          ? ext.accent_color
          : "#64748b";
        meta.appendChild(dot);

        const info = document.createElement("div");
        info.className = "profile-card-info";

        const nameEl = document.createElement("div");
        nameEl.className = "profile-card-name";
        nameEl.textContent = ext.name;
        info.appendChild(nameEl);

        const pathEl = document.createElement("div");
        pathEl.className = "profile-card-sub";
        pathEl.textContent = ext.display_path;
        pathEl.title = ext.display_path;
        info.appendChild(pathEl);

        meta.appendChild(info);
        card.appendChild(meta);

        const browserBadge = document.createElement("span");
        browserBadge.className = "badge-pill";
        browserBadge.textContent = BROWSER_LABELS[ext.browser] || ext.browser;
        card.appendChild(browserBadge);

        card.addEventListener("click", () => {
          state.profilesUi.selectedDetectedId = ext.id;
          if (!dom.importNewProfileName.value.trim()) {
            const bName = BROWSER_LABELS[ext.browser] || ext.browser;
            dom.importNewProfileName.value = bName + " — " + ext.name;
          }
          renderExternalProfilesSection();
        });

        frag.appendChild(card);
      }
      dom.externalProfilesList.replaceChildren(frag);

      const selected = detected.find((p) => p.id === state.profilesUi.selectedDetectedId);
      if (selected) {
        dom.importOptionsCard.classList.remove("is-hidden");
        const bName = BROWSER_LABELS[selected.browser] || selected.browser;
        dom.importSelectedTitle.textContent =
          "Importar de " + bName + " (" + selected.name + ")";
      } else {
        dom.importOptionsCard.classList.add("is-hidden");
      }
    }

    const summary = state.profilesUi.lastSummary;
    if (summary) {
      dom.importSummaryCard.classList.remove("is-hidden");
      const title = document.createElement("div");
      title.className = "import-summary-title";
      const browserName = BROWSER_LABELS[summary.source_browser] || summary.source_browser;
      title.textContent =
        (summary.created_new_profile
          ? "Novo perfil criado: "
          : "Mesclado no perfil: ") + summary.target_profile_name;

      const stats = document.createElement("div");
      stats.className = "import-summary-stats";
      stats.textContent =
        "Origem: " +
        browserName +
        " (" +
        summary.source_name +
        ") · " +
        summary.bookmarks_imported +
        " favoritos importados · " +
        summary.history_imported +
        " itens de histórico importados.";

      dom.importSummaryCard.replaceChildren(title, stats);
    } else {
      dom.importSummaryCard.classList.add("is-hidden");
    }
  }

  function triggerImport(mode) {
    const detectedId = state.profilesUi.selectedDetectedId;
    if (!detectedId) return;

    const importBookmarks = dom.importChkBookmarks.checked;
    const importHistory = dom.importChkHistory.checked;
    if (!importBookmarks && !importHistory) {
      showToast("Selecione ao menos Favoritos ou Histórico para importar.", true);
      return;
    }

    const rawName = dom.importNewProfileName.value.trim();
    const newProfileName = mode === "new_profile" && rawName.length > 0 ? rawName : null;

    sendIpc({
      type: "import_external_profile",
      detected_id: detectedId,
      mode: mode,
      new_profile_name: newProfileName,
      import_bookmarks: importBookmarks,
      import_history: importHistory,
    });
  }

  /* =========================================================================
   * Modal 3: Configurações & Performance
   * ========================================================================= */
  function renderSettingsModal() {
    const settings = state.snapshot.settings || DEFAULT_SETTINGS;

    // 4 Temas
    const themeFrag = document.createDocumentFragment();
    for (const theme of THEME_DEFINITIONS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "theme-card-btn";
      if (settings.theme === theme.id) btn.classList.add("is-selected");

      const preview = document.createElement("span");
      preview.className = "theme-preview-dot";
      preview.style.backgroundColor = theme.preview;
      btn.appendChild(preview);

      const label = document.createElement("span");
      label.textContent = theme.label;
      btn.appendChild(label);

      btn.addEventListener("click", () => {
        updateSettings({ theme: theme.id });
      });
      themeFrag.appendChild(btn);
    }
    dom.settingsThemeGrid.replaceChildren(themeFrag);

    // Cor de destaque
    renderProfileColorSwatches(
      dom.settingsAccentSwatches,
      settings.accent_color,
      (hex) => {
        updateSettings({ accent_color: hex });
      }
    );
    if (document.activeElement !== dom.settingsAccentHex) {
      dom.settingsAccentHex.value = settings.accent_color || "#3b82f6";
    }

    // Layout
    dom.btnLayoutVertical.classList.toggle("is-selected", settings.layout_mode !== "horizontal");
    dom.btnLayoutHorizontal.classList.toggle("is-selected", settings.layout_mode === "horizontal");

    // Busca, timeout, max warm, badge
    dom.settingsSearchEngine.value = settings.search_engine || "google";
    dom.settingsIdleTimeout.value = String(
      settings.idle_timeout_secs !== undefined ? settings.idle_timeout_secs : 300
    );
    const maxWarm = Math.min(12, Math.max(2, Number(settings.max_warm_tabs || 4)));
    dom.settingsMaxWarm.value = String(maxWarm);
    dom.settingsMaxWarmValue.textContent = String(maxWarm);
    dom.settingsShowHibernatedBadge.checked = settings.show_hibernated_badge !== false;

    // Whitelist
    const whitelist = settings.hibernation_whitelist || [];
    const wlFrag = document.createDocumentFragment();
    if (whitelist.length === 0) {
      const empty = document.createElement("span");
      empty.className = "profile-card-sub";
      empty.textContent = "Nenhum domínio protegido.";
      wlFrag.appendChild(empty);
    } else {
      for (const domain of whitelist) {
        const chip = document.createElement("span");
        chip.className = "whitelist-chip";

        const text = document.createElement("span");
        text.textContent = domain;
        chip.appendChild(text);

        const removeBtn = document.createElement("button");
        removeBtn.type = "button";
        removeBtn.className = "whitelist-remove-btn";
        removeBtn.textContent = "×";
        removeBtn.title = "Remover " + domain;
        removeBtn.addEventListener("click", () => {
          sendIpc({ type: "toggle_whitelist_domain", domain });
        });
        chip.appendChild(removeBtn);

        wlFrag.appendChild(chip);
      }
    }
    dom.whitelistTags.replaceChildren(wlFrag);
    if (dom.settingsAutoCheckUpdates) {
      dom.settingsAutoCheckUpdates.checked = settings.auto_check_updates !== false;
    }
    renderUpdateStatus();
  }

  function renderUpdateStatus() {
    const u = state.updateState || { status: "idle", current_version: "0.1.0" };
    const current = u.current_version || "0.1.0";

    if (dom.updatesVersionLabel) {
      dom.updatesVersionLabel.textContent = "Vela v" + current;
    }
    if (dom.btnUpdateBadge && dom.updatePillLabel) {
      if (u.status === "available") {
        dom.btnUpdateBadge.classList.remove("is-hidden");
        dom.updatePillLabel.textContent = "v" + u.version;
      } else if (u.status === "installed") {
        dom.btnUpdateBadge.classList.remove("is-hidden");
        dom.updatePillLabel.textContent = "Reiniciar";
      } else {
        dom.btnUpdateBadge.classList.add("is-hidden");
      }
    }
    if (!dom.updatesStatusText || !dom.updateAvailableCard || !dom.btnCheckUpdates) return;

    dom.btnCheckUpdates.disabled = u.status === "checking" || u.status === "installing";
    if (dom.btnInstallUpdate) {
      dom.btnInstallUpdate.disabled = u.status === "installing";
      dom.btnInstallUpdate.textContent =
        u.status === "installing" ? "Instalando…" : "Baixar e instalar";
    }

    switch (u.status) {
      case "checking":
        dom.updatesStatusText.textContent = "Verificando GitHub Releases…";
        dom.updateAvailableCard.classList.add("is-hidden");
        break;
      case "up_to_date":
        dom.updatesStatusText.textContent = "Você está na versão mais recente (v" + current + ").";
        dom.updateAvailableCard.classList.add("is-hidden");
        break;
      case "available":
        dom.updatesStatusText.textContent = "Nova versão disponível: v" + u.version;
        dom.updateAvailableCard.classList.remove("is-hidden");
        if (dom.updateAvailableTitle) {
          dom.updateAvailableTitle.textContent =
            "Vela v" + u.version + " (" + (u.asset_name || "release") + ")";
        }
        if (dom.updateAvailableNotes) {
          dom.updateAvailableNotes.textContent =
            u.release_notes && u.release_notes.trim().length > 0
              ? u.release_notes.trim()
              : "Pacote verificado via SHA-256 pronto para instalação.";
        }
        break;
      case "installing":
        dom.updatesStatusText.textContent = "Baixando e validando v" + u.version + "…";
        dom.updateAvailableCard.classList.remove("is-hidden");
        break;
      case "installed":
        dom.updatesStatusText.textContent =
          "v" + u.version + " instalada! Reinicie o Vela para usar a nova versão.";
        dom.updateAvailableCard.classList.add("is-hidden");
        break;
      case "error":
        dom.updatesStatusText.textContent = "Erro: " + (u.message || "falha ao verificar");
        dom.updateAvailableCard.classList.add("is-hidden");
        break;
      default:
        dom.updatesStatusText.textContent = "Pronto para verificar atualizações";
        dom.updateAvailableCard.classList.add("is-hidden");
        break;
    }
  }

  function renderShortcutsTable() {
    const frag = document.createDocumentFragment();
    for (const item of SHORTCUT_DEFINITIONS) {
      const row = document.createElement("div");
      row.className = "shortcut-row";

      const desc = document.createElement("span");
      desc.className = "shortcut-desc";
      desc.textContent = item.desc;
      row.appendChild(desc);

      const kbd = document.createElement("kbd");
      kbd.className = "kbd-mini";
      kbd.textContent = item.keys;
      row.appendChild(kbd);

      frag.appendChild(row);
    }
    dom.shortcutsTable.replaceChildren(frag);
  }

  /* =========================================================================
   * Toasts
   * ========================================================================= */
  function showToast(message, isError, isSuccess) {
    if (!dom.toastContainer || !message) return;
    const toast = document.createElement("div");
    toast.className = "toast-item";
    if (isError) toast.classList.add("is-error");
    else if (isSuccess) toast.classList.add("is-success");
    toast.textContent = String(message);
    dom.toastContainer.appendChild(toast);

    setTimeout(() => {
      toast.remove();
    }, 3800);
  }

  /* =========================================================================
   * Atalhos de Teclado & Ações
   * ========================================================================= */
  function cycleActiveTab(direction) {
    const tabs = state.snapshot.tabs || [];
    if (tabs.length < 2) return;
    const currentIndex = tabs.findIndex((t) => t.id === state.snapshot.active_tab_id);
    const base = currentIndex === -1 ? 0 : currentIndex;
    const nextIndex = (base + direction + tabs.length) % tabs.length;
    sendIpc({ type: "activate_tab", id: tabs[nextIndex].id });
  }

  function handleShortcutAction(action) {
    switch (action) {
      case "new_tab":
        sendIpc({ type: "new_tab", url: null });
        break;
      case "close_tab":
        if (state.snapshot.active_tab_id != null) {
          sendIpc({ type: "close_tab", id: state.snapshot.active_tab_id });
        }
        break;
      case "focus_omnibox":
        if (state.overlayStack.length > 0) {
          while (state.overlayStack.length > 0) closeTopOverlay();
        }
        window.scrollTo(0, 0);
        dom.omniboxInput.focus();
        dom.omniboxInput.select();
        break;
      case "reload":
        sendIpc({ type: "reload" });
        break;
      case "toggle_sidebar":
        sendIpc({ type: "toggle_sidebar" });
        break;
      case "command_palette":
        toggleOverlay("command-palette");
        break;
      case "profiles":
        toggleOverlay("profiles");
        break;
      case "settings":
        toggleOverlay("settings");
        break;
      case "hibernate_inactive":
        sendIpc({ type: "hibernate_inactive" });
        break;
      case "next_tab":
        cycleActiveTab(1);
        break;
      case "prev_tab":
        cycleActiveTab(-1);
        break;
      case "escape":
        if (!closeTopOverlay() && document.activeElement === dom.omniboxInput) {
          dom.omniboxInput.blur();
          renderToolbar();
        }
        break;
      default:
        break;
    }
  }

  function handleGlobalKeydown(e) {
    if (e.key === "Escape") {
      if (closeTopOverlay()) {
        e.preventDefault();
        return;
      }
      if (document.activeElement === dom.omniboxInput) {
        e.preventDefault();
        dom.omniboxInput.blur();
        renderToolbar();
      }
      return;
    }

    const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
    if (!mod) return;

    const key = e.key.toLowerCase();

    if (e.key === "Tab") {
      e.preventDefault();
      cycleActiveTab(e.shiftKey ? -1 : 1);
      return;
    }

    if (e.shiftKey && key === "m") {
      e.preventDefault();
      toggleOverlay("profiles");
      return;
    }

    if (e.shiftKey && key === "h") {
      e.preventDefault();
      sendIpc({ type: "hibernate_inactive" });
      return;
    }

    if (e.shiftKey) return;

    switch (key) {
      case "t":
        e.preventDefault();
        sendIpc({ type: "new_tab", url: null });
        break;
      case "w":
        e.preventDefault();
        if (state.snapshot.active_tab_id != null) {
          sendIpc({ type: "close_tab", id: state.snapshot.active_tab_id });
        }
        break;
      case "l":
        e.preventDefault();
        handleShortcutAction("focus_omnibox");
        break;
      case "r":
        e.preventDefault();
        sendIpc({ type: "reload" });
        break;
      case "b":
        e.preventDefault();
        sendIpc({ type: "toggle_sidebar" });
        break;
      case "k":
        e.preventDefault();
        toggleOverlay("command-palette");
        break;
      default:
        break;
    }
  }

  /* =========================================================================
   * Receptor de Eventos do Core (CoreEvent)
   * ========================================================================= */
  window.__velaOnEvent = function (event) {
    if (!event || typeof event !== "object") return;

    switch (event.type) {
      case "state_sync":
        if (event.snapshot) {
          state.snapshot = event.snapshot;
          renderShell();
        }
        break;

      case "tab_updated":
        if (event.tab) {
          const tabs = state.snapshot.tabs || [];
          const idx = tabs.findIndex((t) => t.id === event.tab.id);
          if (idx !== -1) {
            tabs[idx] = event.tab;
          } else {
            tabs.push(event.tab);
          }
          state.snapshot.active_count = tabs.filter((t) => t.lifecycle === "active").length;
          state.snapshot.warm_count = tabs.filter((t) => t.lifecycle === "warm").length;
          state.snapshot.hibernated_count = tabs.filter(
            (t) => t.lifecycle === "hibernated"
          ).length;
          renderTabs();
          if (event.tab.id === state.snapshot.active_tab_id) {
            renderToolbar();
            renderHomeView();
          }
        }
        break;

      case "search_results":
        if (event.query === state.palette.query) {
          state.palette.items = Array.isArray(event.items) ? event.items : [];
          state.palette.selectedIndex = 0;
          renderPaletteResults();
        }
        break;

      case "external_profiles_detected":
        state.profilesUi.detecting = false;
        state.profilesUi.detectedProfiles = Array.isArray(event.profiles) ? event.profiles : [];
        if (state.profilesUi.detectedProfiles.length > 0) {
          const first = state.profilesUi.detectedProfiles[0];
          state.profilesUi.selectedDetectedId = first.id;
          const bName = BROWSER_LABELS[first.browser] || first.browser;
          dom.importNewProfileName.value = bName + " — " + first.name;
        } else {
          state.profilesUi.selectedDetectedId = null;
        }
        renderExternalProfilesSection();
        break;

      case "import_completed":
        if (event.summary) {
          state.profilesUi.lastSummary = event.summary;
          renderExternalProfilesSection();
          showToast(
            "Importação concluída: " +
              event.summary.bookmarks_imported +
              " favoritos e " +
              event.summary.history_imported +
              " itens de histórico.",
            false,
            true
          );
        }
        break;

      case "update_status":
        if (event.state) {
          state.updateState = event.state;
          renderUpdateStatus();
        }
        break;

      case "toast":
        showToast(event.message, Boolean(event.is_error), false);
        break;

      case "shortcut_triggered":
        if (event.action) {
          handleShortcutAction(event.action);
        }
        break;

      default:
        break;
    }
  };

  /* =========================================================================
   * Inicialização do DOM
   * ========================================================================= */
  function cacheDom() {
    dom.topTabsPinned = $("top-tabs-pinned");
    dom.topTabsList = $("top-tabs-list");
    dom.topTabStats = $("top-tab-stats");
    dom.btnTopNewTab = $("btn-top-new-tab");

    dom.btnToggleSidebar = $("btn-toggle-sidebar");
    dom.btnBack = $("btn-back");
    dom.btnForward = $("btn-forward");
    dom.btnReload = $("btn-reload");
    dom.omniboxForm = $("omnibox-form");
    dom.omniboxSecurity = $("omnibox-security");
    dom.omniboxInput = $("omnibox-input");
    dom.btnBookmark = $("btn-bookmark");
    dom.btnHibernateInactive = $("btn-hibernate-inactive");
    dom.btnToggleLayout = $("btn-toggle-layout");
    dom.btnCommandPalette = $("btn-command-palette");
    dom.btnUpdateBadge = $("btn-update-badge");
    dom.updatePillLabel = $("update-pill-label");
    dom.btnProfilePill = $("btn-profile-pill");
    dom.profilePillDot = $("profile-pill-dot");
    dom.profilePillName = $("profile-pill-name");
    dom.btnSettings = $("btn-settings");

    dom.sidebarPinnedSection = $("sidebar-pinned-section");
    dom.sidebarPinnedGrid = $("sidebar-pinned-grid");
    dom.sidebarTabsList = $("sidebar-tabs-list");
    dom.sidebarTabStats = $("sidebar-tab-stats");
    dom.btnSidebarNewTab = $("btn-sidebar-new-tab");
    dom.btnSidebarHibernate = $("btn-sidebar-hibernate");
    dom.iconSidebarNewTab = $("icon-sidebar-new-tab");
    dom.iconSidebarHibernate = $("icon-sidebar-hibernate");

    dom.homeView = $("home-view");
    dom.homeEngineBadge = $("home-engine-badge");
    dom.homeSearchForm = $("home-search-form");
    dom.homeSearchIcon = $("home-search-icon");
    dom.homeSearchInput = $("home-search-input");
    dom.btnHomeAddShortcut = $("btn-home-add-shortcut");
    dom.homeShortcutEditor = $("home-shortcut-editor");
    dom.homeShortcutTitle = $("home-shortcut-title");
    dom.homeShortcutUrl = $("home-shortcut-url");
    dom.btnHomeEditorCancel = $("btn-home-editor-cancel");
    dom.homeShortcutsGrid = $("home-shortcuts-grid");

    dom.contentEmptyState = $("content-empty-state");
    dom.btnEmptyNewTab = $("btn-empty-new-tab");

    dom.modalPalette = $("modal-command-palette");
    dom.paletteSearchIcon = $("palette-search-icon");
    dom.paletteInput = $("palette-input");
    dom.paletteResults = $("palette-results");

    dom.modalProfiles = $("modal-profiles");
    dom.btnCloseProfiles = $("btn-close-profiles");
    dom.profilesList = $("profiles-list");
    dom.createProfileForm = $("create-profile-form");
    dom.newProfileName = $("new-profile-name");
    dom.newProfileTheme = $("new-profile-theme");
    dom.newProfileSwatches = $("new-profile-swatches");
    dom.btnDetectProfiles = $("btn-detect-profiles");
    dom.externalProfilesStatus = $("external-profiles-status");
    dom.externalProfilesList = $("external-profiles-list");
    dom.importOptionsCard = $("import-options-card");
    dom.importSelectedTitle = $("import-selected-title");
    dom.importChkBookmarks = $("import-chk-bookmarks");
    dom.importChkHistory = $("import-chk-history");
    dom.importNewProfileName = $("import-new-profile-name");
    dom.btnImportNew = $("btn-import-new");
    dom.btnImportMerge = $("btn-import-merge");
    dom.importSummaryCard = $("import-summary-card");

    dom.modalSettings = $("modal-settings");
    dom.btnCloseSettings = $("btn-close-settings");
    dom.settingsThemeGrid = $("settings-theme-grid");
    dom.settingsAccentSwatches = $("settings-accent-swatches");
    dom.settingsAccentHex = $("settings-accent-hex");
    dom.btnLayoutVertical = $("btn-layout-vertical");
    dom.btnLayoutHorizontal = $("btn-layout-horizontal");
    dom.settingsSearchEngine = $("settings-search-engine");
    dom.settingsIdleTimeout = $("settings-idle-timeout");
    dom.settingsMaxWarm = $("settings-max-warm");
    dom.settingsMaxWarmValue = $("settings-max-warm-value");
    dom.settingsShowHibernatedBadge = $("settings-show-hibernated-badge");
    dom.whitelistForm = $("whitelist-form");
    dom.whitelistDomainInput = $("whitelist-domain-input");
    dom.whitelistTags = $("whitelist-tags");
    dom.updatesVersionLabel = $("updates-version-label");
    dom.updatesStatusText = $("updates-status-text");
    dom.btnCheckUpdates = $("btn-check-updates");
    dom.settingsAutoCheckUpdates = $("settings-auto-check-updates");
    dom.updateAvailableCard = $("update-available-card");
    dom.updateAvailableTitle = $("update-available-title");
    dom.updateAvailableNotes = $("update-available-notes");
    dom.btnInstallUpdate = $("btn-install-update");
    dom.shortcutsTable = $("shortcuts-table");

    dom.toastContainer = $("toast-container");
  }

  function initIcons() {
    setButtonIcon(dom.btnTopNewTab, "plus");
    setButtonIcon(dom.btnToggleSidebar, "sidebar");
    setButtonIcon(dom.btnBack, "back");
    setButtonIcon(dom.btnForward, "forward");
    setButtonIcon(dom.btnReload, "reload");
    setButtonIcon(dom.omniboxSecurity, "search");
    setButtonIcon(dom.btnBookmark, "star");
    setButtonIcon(dom.btnHibernateInactive, "moon");
    setButtonIcon(dom.btnToggleLayout, "layout-horizontal");
    setButtonIcon(dom.btnCommandPalette, "command");
    setButtonIcon(dom.btnSettings, "settings");
    setButtonIcon(dom.iconSidebarNewTab, "plus");
    setButtonIcon(dom.iconSidebarHibernate, "moon");
    setButtonIcon(dom.homeSearchIcon, "search");
    setButtonIcon(dom.paletteSearchIcon, "search");
    setButtonIcon(dom.btnCloseProfiles, "close");
    setButtonIcon(dom.btnCloseSettings, "close");
  }

  function bindEvents() {
    // Navegação & Toolbar
    dom.btnToggleSidebar.addEventListener("click", () => sendIpc({ type: "toggle_sidebar" }));
    dom.btnBack.addEventListener("click", () => sendIpc({ type: "go_back" }));
    dom.btnForward.addEventListener("click", () => sendIpc({ type: "go_forward" }));
    dom.btnReload.addEventListener("click", () => sendIpc({ type: "reload" }));
    dom.btnBookmark.addEventListener("click", () => sendIpc({ type: "toggle_bookmark" }));
    dom.btnHibernateInactive.addEventListener("click", () =>
      sendIpc({ type: "hibernate_inactive" })
    );

    dom.btnToggleLayout.addEventListener("click", () => {
      const current =
        state.snapshot.settings && state.snapshot.settings.layout_mode === "horizontal"
          ? "horizontal"
          : "vertical";
      sendIpc({
        type: "set_layout",
        mode: current === "vertical" ? "horizontal" : "vertical",
      });
    });

    dom.btnCommandPalette.addEventListener("click", () => openOverlay("command-palette"));
    dom.btnProfilePill.addEventListener("click", () => openOverlay("profiles"));
    dom.btnSettings.addEventListener("click", () => openOverlay("settings"));

    dom.btnTopNewTab.addEventListener("click", () => sendIpc({ type: "new_tab", url: null }));
    dom.btnSidebarNewTab.addEventListener("click", () => sendIpc({ type: "new_tab", url: null }));
    dom.btnEmptyNewTab.addEventListener("click", () => sendIpc({ type: "new_tab", url: null }));
    dom.btnSidebarHibernate.addEventListener("click", () =>
      sendIpc({ type: "hibernate_inactive" })
    );

    dom.omniboxForm.addEventListener("submit", (e) => {
      e.preventDefault();
      const val = dom.omniboxInput.value.trim();
      if (val.length > 0) {
        sendIpc({ type: "navigate", url_or_query: val });
        dom.omniboxInput.blur();
      }
    });

    dom.omniboxInput.addEventListener("focus", () => {
      dom.omniboxInput.select();
    });

    if (dom.homeSearchForm) {
      dom.homeSearchForm.addEventListener("submit", (e) => {
        e.preventDefault();
        const val = dom.homeSearchInput ? dom.homeSearchInput.value.trim() : "";
        if (val.length > 0) {
          sendIpc({ type: "navigate", url_or_query: val });
          dom.homeSearchInput.value = "";
        }
      });
    }

    if (dom.btnHomeAddShortcut) {
      dom.btnHomeAddShortcut.addEventListener("click", () => {
        if (state.homeEditor.open && !state.homeEditor.editingId) {
          closeHomeShortcutEditor();
        } else {
          openHomeShortcutEditor(null);
        }
      });
    }

    if (dom.btnHomeEditorCancel) {
      dom.btnHomeEditorCancel.addEventListener("click", () => closeHomeShortcutEditor());
    }

    if (dom.homeShortcutEditor) {
      dom.homeShortcutEditor.addEventListener("submit", (e) => {
        e.preventDefault();
        const title = dom.homeShortcutTitle ? dom.homeShortcutTitle.value.trim() : "";
        const url = dom.homeShortcutUrl ? dom.homeShortcutUrl.value.trim() : "";
        if (!title || !url) return;
        if (state.homeEditor.editingId) {
          sendIpc({
            type: "update_home_shortcut",
            id: state.homeEditor.editingId,
            title,
            url,
          });
        } else {
          sendIpc({
            type: "add_home_shortcut",
            title,
            url,
          });
        }
        closeHomeShortcutEditor();
      });
    }

    // Command Palette
    dom.modalPalette.addEventListener("click", (e) => {
      if (e.target === dom.modalPalette) closeOverlay("command-palette");
    });

    dom.paletteInput.addEventListener("input", () => {
      state.palette.query = dom.paletteInput.value;
      sendIpc({ type: "search", query: state.palette.query });
    });

    dom.paletteInput.addEventListener("keydown", (e) => {
      const flat = state.palette.flatEntries || [];
      if (e.key === "ArrowDown") {
        e.preventDefault();
        if (flat.length > 0) {
          state.palette.selectedIndex = (state.palette.selectedIndex + 1) % flat.length;
          updatePaletteSelection();
        }
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        if (flat.length > 0) {
          state.palette.selectedIndex =
            (state.palette.selectedIndex - 1 + flat.length) % flat.length;
          updatePaletteSelection();
        }
      } else if (e.key === "Enter") {
        e.preventDefault();
        const entry = flat[state.palette.selectedIndex];
        activatePaletteEntry(entry, e.ctrlKey || e.metaKey);
      }
    });

    // Modal Perfis & Importação
    dom.modalProfiles.addEventListener("click", (e) => {
      if (e.target === dom.modalProfiles) closeOverlay("profiles");
    });
    dom.btnCloseProfiles.addEventListener("click", () => closeOverlay("profiles"));

    dom.createProfileForm.addEventListener("submit", (e) => {
      e.preventDefault();
      const name = dom.newProfileName.value.trim();
      if (!name) return;
      sendIpc({
        type: "create_profile",
        name: name,
        accent_color: state.profilesUi.newProfileColor,
        theme: dom.newProfileTheme.value,
      });
      dom.newProfileName.value = "";
    });

    dom.btnDetectProfiles.addEventListener("click", () => {
      state.profilesUi.detecting = true;
      state.profilesUi.lastSummary = null;
      renderExternalProfilesSection();
      sendIpc({ type: "detect_external_profiles" });
    });

    dom.btnImportNew.addEventListener("click", () => triggerImport("new_profile"));
    dom.btnImportMerge.addEventListener("click", () => triggerImport("merge_current"));

    // Modal Configurações
    dom.modalSettings.addEventListener("click", (e) => {
      if (e.target === dom.modalSettings) closeOverlay("settings");
    });
    dom.btnCloseSettings.addEventListener("click", () => closeOverlay("settings"));

    dom.btnLayoutVertical.addEventListener("click", () => {
      updateSettings({ layout_mode: "vertical" });
    });
    dom.btnLayoutHorizontal.addEventListener("click", () => {
      updateSettings({ layout_mode: "horizontal" });
    });

    dom.settingsAccentHex.addEventListener("change", () => {
      const hex = dom.settingsAccentHex.value.trim();
      if (isValidHexColor(hex)) {
        updateSettings({ accent_color: hex });
      } else {
        showToast("Cor hexadecimal inválida (use #RRGGBB).", true);
        renderSettingsModal();
      }
    });

    dom.settingsSearchEngine.addEventListener("change", () => {
      updateSettings({ search_engine: dom.settingsSearchEngine.value });
    });

    dom.settingsIdleTimeout.addEventListener("change", () => {
      updateSettings({ idle_timeout_secs: Number(dom.settingsIdleTimeout.value) });
    });

    dom.settingsMaxWarm.addEventListener("input", () => {
      dom.settingsMaxWarmValue.textContent = dom.settingsMaxWarm.value;
    });

    dom.settingsMaxWarm.addEventListener("change", () => {
      updateSettings({ max_warm_tabs: Number(dom.settingsMaxWarm.value) });
    });

    dom.settingsShowHibernatedBadge.addEventListener("change", () => {
      updateSettings({ show_hibernated_badge: dom.settingsShowHibernatedBadge.checked });
      renderTabs();
    });

    dom.whitelistForm.addEventListener("submit", (e) => {
      e.preventDefault();
      const domain = dom.whitelistDomainInput.value.trim();
      if (!domain) return;
      sendIpc({ type: "toggle_whitelist_domain", domain });
      dom.whitelistDomainInput.value = "";
    });

    if (dom.btnUpdateBadge) {
      dom.btnUpdateBadge.addEventListener("click", () => openOverlay("settings"));
    }
    if (dom.btnCheckUpdates) {
      dom.btnCheckUpdates.addEventListener("click", () => sendIpc({ type: "check_for_updates" }));
    }
    if (dom.btnInstallUpdate) {
      dom.btnInstallUpdate.addEventListener("click", () => sendIpc({ type: "install_update" }));
    }
    if (dom.settingsAutoCheckUpdates) {
      dom.settingsAutoCheckUpdates.addEventListener("change", () => {
        updateSettings({ auto_check_updates: dom.settingsAutoCheckUpdates.checked });
      });
    }

    document.addEventListener("keydown", handleGlobalKeydown);
  }

  document.addEventListener("DOMContentLoaded", () => {
    cacheDom();
    initIcons();
    renderShortcutsTable();
    bindEvents();
    renderShell();
    sendIpc({ type: "ready" });
  });
})();
