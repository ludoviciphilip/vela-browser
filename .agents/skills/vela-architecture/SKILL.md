---
name: vela-architecture
description: Guide for adding features, IPC commands, layout adjustments, or WebView engine changes to Vela Browser while preserving crate boundaries, Wayland/X11 compatibility, and the overlay airspace protocol.
---

# Vela Architecture Skill

Use this skill whenever you add a feature, modify IPC types, change window/viewport geometry, or edit `crates/vela-engine` or `src/main.rs`.

## 1. Crate Responsibility Matrix

- `crates/vela-core`: Pure domain logic (`ipc.rs`, `tabs.rs`, `layout.rs`, `url_policy.rs`). No I/O, no `wry`/`tao`, no SQLite.
- `crates/vela-storage`: `ProfileRegistry` (`profiles.json`) and `ProfileDb` (`rusqlite` WAL + FTS5) with Unix `0700`/`0600` enforcement.
- `crates/vela-import`: Read-only profile discovery and import from Chrome/Chromium/Brave/Edge and Firefox.
- `crates/vela-engine`: `WebEngine` trait & `WryEngine` (`tao` + `wry`), isolated `WebContext` per profile, Shell WebView + per-tab child WebViews.
- `crates/vela-ui`: Embedded HTML/CSS/JS Shell UI with runtime SHA-256 CSP.
- `crates/vela-updater`: GitHub Releases updater with HTTPS host allowlist and SHA-256 verification.
- `src/main.rs`: `tao` event loop, `BrowserController`, background threads (`HibernationTick`, updater channel), and global shortcut routing.

## 2. Adding a New IPC Feature (Checklist)

1. Define the command in `UiCommand` and/or event in `CoreEvent` inside `crates/vela-core/src/ipc.rs`:
   - Keep `#[serde(deny_unknown_fields)]` on `UiCommand` and nested input structs.
   - Add field length/control-char validation in `validate_ui_command` for any new string field.
   - Add `#[serde(default = "...")]` when extending `ProfileSettings` so existing `profiles.json` files deserialize cleanly.
2. Handle the command in `BrowserController::handle_ui_command` in `src/main.rs`.
   - Offload blocking network or archive I/O to a background `std::thread::spawn` communicating via `mpsc` + `EventLoopProxy<AppEvent>`.
3. Wire the UI side in `crates/vela-ui/assets/app.js` (`sendIpc(...)` and `window.__velaOnEvent`).
4. Update `docs/IPC_PROTOCOL.md` to document the new message.

## 3. Multi-WebView & Layout Rules

- **Linux Wayland + X11:** `crates/vela-engine/src/lib.rs` must keep `window.default_vbox()` + `gtk::Fixed` + `WebViewBuilderExtUnix::build_gtk(&fixed)` on `#[cfg(target_os = "linux")]`. Never switch Linux back to `build_as_child(&window)` (it breaks Wayland).
- **Geometry sync:** Keep `TOOLBAR_HEIGHT` (`44.0`), `TABBAR_HEIGHT` (`38.0`), and `SIDEBAR_WIDTH` (`240.0`) in `crates/vela-core/src/layout.rs` identical to `--toolbar-h`, `--tabbar-h`, and `--sidebar-w` in `crates/vela-ui/assets/styles.css`.
- **Airspace Problem:** Any modal/overlay in the UI must go through `openOverlay` / `closeOverlay` in `app.js`, which emits `set_overlay_open` on `0 -> 1` and `1 -> 0`.

## 4. Verification

```bash
node --check crates/vela-ui/assets/app.js
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
