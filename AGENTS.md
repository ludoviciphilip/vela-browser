# AGENTS.md — AI Collaboration Guide for Vela Browser

This file is the canonical guide for AI coding agents working on **Vela Browser** (`ludoviciphilip/vela-browser`), including Antigravity, Hermes / Claude Opus 5.5, Claude Code, and Codex.

All code comments, commit messages, documentation, and skills in this repository are maintained in **English**.

---

## 1. Engineering Priorities

Always optimize decisions in this priority order:
1. **Performance** — Minimal main-thread blocking; heavy I/O (update checks, archive downloads, bulk DB work) runs off the UI event loop.
2. **Low RAM & CPU Footprint** — Aggressive tab hibernation (destroy unused child WebViews), lazy session restore, no JS frameworks or bundlers in the Shell UI.
3. **Beauty & Customization** — Clean Arc/Zen-inspired UI with 4 themes, dynamic per-profile accent colors, and vertical/horizontal layout parity.
4. **Cross-Browser & Cross-Platform Compatibility** — Linux (both Wayland and X11), macOS, and Windows; reliable Chrome/Chromium/Brave/Edge and Firefox profile import.

---

## 2. Workspace Layout & Crate Boundaries

```text
/
├── src/main.rs                 # `tao` event loop, BrowserController, IPC routing, background threads
├── crates/
│   ├── vela-core/              # Pure logic: IPC types, TabManager/hibernation, ViewportRect, URL policy
│   ├── vela-storage/           # ProfileRegistry (`profiles.json`), ProfileDb (SQLite WAL + FTS5), Unix 0700/0600
│   ├── vela-import/            # Chrome/Chromium/Brave/Edge & Firefox profile discovery + read-only import
│   ├── vela-engine/            # `WebEngine` trait & `WryEngine` (`tao` + `wry`, per-profile `WebContext`)
│   ├── vela-ui/                # Embedded Shell UI (`assets/index.html`, `styles.css`, `app.js`) + SHA-256 CSP
│   └── vela-updater/           # GitHub Releases updater with HTTPS host allowlist & SHA-256 verification
├── docs/                       # Architecture, IPC protocol, Security model, Roadmap
└── .agents/skills/             # Portable SKILL.md workflows for AI agents
```

Keep dependencies acyclic:
- `vela-core` has zero dependency on UI, storage, engine, import, or updater.
- `vela-ui` has zero dependency on `vela-core` (only `sha2` + `base64` to compute CSP hashes at runtime).
- `vela-engine` depends on `vela-core` and `vela-storage` (for secure directory creation), never on `vela-updater` or `vela-import`.

---

## 3. Non-Negotiable Technical & Security Invariants

Never violate any of the following invariants:

1. **Linux Wayland & X11 Multi-WebView (`crates/vela-engine/src/lib.rs`):**
   - `build_as_child(&window)` fails on Wayland.
   - On `#[cfg(target_os = "linux")]`, always attach a `gtk::Fixed` to `window.default_vbox()` and build both the Shell WebView and all tab WebViews with `WebViewBuilderExtUnix::build_gtk(&fixed)` + `.with_bounds(rect)`.
   - On Windows/macOS, use `build_as_child(&window)`.
2. **Viewport Geometry Sync (`vela-core/src/layout.rs` ↔ `vela-ui/assets/styles.css`):**
   - Backend constants (`TOOLBAR_HEIGHT = 44.0`, `TABBAR_HEIGHT = 38.0`, `SIDEBAR_WIDTH = 240.0`) must match CSS tokens (`--toolbar-h: 44px`, `--tabbar-h: 38px`, `--sidebar-w: 240px`) at all times.
3. **Airspace Problem (Modal Overlays):**
   - Native child WebViews render above the Shell WebView. Whenever the UI opens any modal/overlay (`0 -> 1`), it must emit `UiCommand::SetOverlayOpen { open: true }` so the backend hides the active child WebView (`set_tab_visible(..., false)`), and restore it (`open: false`) only when the last overlay closes (`1 -> 0`).
4. **Shell UI XSS Prevention & Strict CSP (`crates/vela-ui/`):**
   - Zero `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval`, `new Function`, or inline `on*=` attributes. Build all dynamic DOM exclusively via `document.createElement`, `document.createElementNS`, `.textContent`, and `addEventListener`.
   - `build_shell_html()` computes exact SHA-256 hashes of `styles.css` and `app.js` and injects them into `<meta http-equiv="Content-Security-Policy">`. Never add `'unsafe-inline'` or `'unsafe-eval'`.
5. **IPC Contract (`crates/vela-core/src/ipc.rs`):**
   - All `UiCommand` variants use `#[serde(deny_unknown_fields)]` and pass `parse_ui_command` (`MAX_IPC_BYTES = 64 KiB`, field length checks, no control chars).
   - `with_ipc_handler` is attached **only** to the Shell WebView, never to tab WebViews.
   - Events sent to the UI must use `encode_core_event_script` (`serde_json::to_string` + U+2028/U+2029 escaping). Never format raw JS strings.
6. **URL Policy (`crates/vela-core/src/url_policy.rs`):**
   - Parse all URLs canonically with `url::Url::parse`. Allow `http`, `https`, `about:blank`, and explicitly mapped `vela://` routes (`home`, `newtab`, `settings`).
   - Web content navigations/popups in `WryEngine` are further restricted to `http`, `https`, and `about:blank` (external pages cannot open `vela://`).
7. **Storage & Profile Isolation (`crates/vela-storage/`):**
   - Enforce `^[a-zA-Z0-9_-]{1,64}$` on `ProfileId`, check `!is_symlink()`, enforce `0700` on directories and `0600` on `profiles.json` and SQLite files (+ `-wal`/`-shm`), and give each profile its own `WebContext`.
8. **Browser Import Safety (`crates/vela-import/`):**
   - Never open source browser databases in-place. Copy `History`/`Bookmarks`/`places.sqlite` into a `0700` `TempDir` and open with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`.
   - Enforce `canonicalize().starts_with(&canonical_root)` and reject `..`/symlinks. Never touch `Login Data`, `Cookies`, `os_crypt`, `logins.json`, `key4.db`, `cookies.sqlite`, or `cert9.db`.
9. **Updater Integrity (`crates/vela-updater/`):**
   - Allow `https://` only on official GitHub hosts, verify SHA-256 against `SHA256SUMS.txt` / `.sha256` before extracting, and reject `..` / absolute archive paths.

---

## 4. Verification Commands

Run these before finishing any task:

```bash
node --check crates/vela-ui/assets/app.js
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

*(If working in a network-restricted environment with a populated Cargo cache, pass `--offline` to `cargo`.)*

---

## 5. Reusable Agent Skills (`.agents/skills/`)

Read the relevant skill before making changes:
- [vela-architecture](.agents/skills/vela-architecture/SKILL.md) — Adding features, IPC messages, layout changes, or engine hooks.
- [vela-security-audit](.agents/skills/vela-security-audit/SKILL.md) — Running the security audit checklist and `rg` invariants.
- [vela-ui-development](.agents/skills/vela-ui-development/SKILL.md) — Editing the vanilla HTML/CSS/JS Shell UI safely.
- [vela-release](.agents/skills/vela-release/SKILL.md) — Bumping versions, tagging `vX.Y.Z`, and verifying GitHub Actions releases.
