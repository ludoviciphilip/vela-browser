# Vela Browser Roadmap

## Implemented (`v0.1.0`)

- [x] Multi-crate Rust workspace (`vela-core`, `vela-storage`, `vela-import`, `vela-engine`, `vela-ui`, `vela-updater`)
- [x] Cross-platform native WebView shell (`tao` + `wry`), including Wayland & X11 support on Linux via `gtk::Fixed` + `build_gtk`
- [x] Dual switchable UI layout (vertical collapsible sidebar & horizontal top tab strip)
- [x] 4 built-in themes (`Vela Dark`, `Vela Light`, `Midnight`, `Nord`) + dynamic per-profile accent colors
- [x] Tab hibernation engine (`Active` / `Warm` / `Hibernated`) with idle timeout + LRU cap, pinned tab & domain whitelist protections, and lazy session restore
- [x] Isolated multi-profile storage (`0700`/`0600` Unix permissions, separate `WebContext` & SQLite WAL + FTS5 DBs)
- [x] Command Palette (`Ctrl+K`) searching open tabs, bookmarks, and FTS5 history
- [x] Chrome, Chromium, Brave, Edge, and Firefox profile discovery + read-only bookmark/history importer
- [x] GitHub Actions CI & automated multi-OS release pipeline with SHA-256 verified self-updates

---

## Planned Next Milestones

### Phase 2 — Native Ad & Tracker Blocking
- Integrate `adblock-rust` (EasyList / EasyPrivacy filters) to block trackers and heavy third-party scripts before execution, further cutting RAM and CPU usage.
- Per-site shield toggle and blocked-request counter in the toolbar.

### Phase 3 — Lightweight Userscript Runtime (`.user.js`)
- `vela-extensions` crate parsing `==UserScript==` headers (`@name`, `@match`, `@exclude`, `@run-at`, `@grant`).
- URL-filtered injection via `with_initialization_script` and sandboxed `GM_getValue` / `GM_setValue` / `GM_addStyle` backed by profile SQLite.
- Dedicated Userscript Manager modal in the Shell UI.

### Phase 4 — Power-User Productivity & Diagnostics
- Per-tab RAM/CPU telemetry panel to visualize hibernation savings in real time.
- Form dirty-state detection before auto-hibernating background tabs.
- Split-view panes and workspace tab groups.
- Additional release targets (`macos-x86_64`, `linux-aarch64`).
