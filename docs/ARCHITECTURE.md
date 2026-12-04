# Architecture Overview

Vela Browser is structured as a modular Rust Cargo workspace that cleanly separates browser state, persistence, external browser import, native WebView rendering, the Shell UI, and self-updating.

---

## 1. Crate Topology & Data Flow

```text
+-------------------------------------------------------------------+
|                        src/main.rs (vela)                         |
|         tao EventLoop  |  BrowserController  |  15s Ticker        |
+-------+----------------+-------------+---------------+------------+
        |                |             |               |
        v                v             v               v
+---------------+ +-------------+ +----------+ +------------------+
|  vela-engine  | |  vela-core  | |vela-import| |  vela-updater    |
| WryEngine     | | TabManager  | | Chrome   | | GitHub Releases  |
| WebContext/tab| | Layout/IPC  | | Firefox  | | SHA-256 + swap   |
+-------+-------+ +------+------+ +----+-----+ +------------------+
        |                |             |
        v                v             v
+---------------+ +----------------------------------+
|    vela-ui    | |          vela-storage            |
| Embedded HTML | | ProfileRegistry (profiles.json)  |
| CSS + JS + CSP| | ProfileDb (SQLite WAL + FTS5)    |
+---------------+ +----------------------------------+
```

### Crate Responsibilities

- **`vela-core`** (`crates/vela-core`):
  - `ipc`: Typed `UiCommand` / `CoreEvent` contract, payload validation, and JS event serialization.
  - `tabs`: `TabManager` and `TabLifecycle` (`Active`, `Warm`, `Hibernated`) with timeout + LRU hibernation policy.
  - `layout`: `ViewportRect` calculation synchronized with CSS dimensions.
  - `url_policy`: Canonical URL allowlist (`http`, `https`, `about:blank`, `vela://`) and Omnibox search normalization.
- **`vela-storage`** (`crates/vela-storage`):
  - `registry`: `ProfileRegistry` managing `profiles.json` and per-profile directories (`0700`).
  - `db`: `ProfileDb` (`rusqlite` bundled with SQLite WAL + FTS5) storing session tabs, history, bookmarks, and settings.
  - `security`: `ProfileId` validation (`^[a-zA-Z0-9_-]{1,64}$`), symlink rejection, and atomic `0600` file writes.
- **`vela-import`** (`crates/vela-import`):
  - `discovery`: Cross-platform detection of Chrome, Chromium, Brave, Edge (`Local State`), and Firefox (`profiles.ini`).
  - `chromium` & `firefox`: Safe read-only extraction of bookmarks and history via temporary copies.
- **`vela-engine`** (`crates/vela-engine`):
  - `WebEngine` trait & `WryEngine` implementation using `tao` (`0.34`) and `wry` (`0.53`).
  - One isolated `WebContext` per `ProfileId`, one full-window Shell WebView, and one child WebView per non-hibernated tab.
- **`vela-ui`** (`crates/vela-ui`):
  - Zero-bundler HTML/CSS/JS embedded via `include_str!`.
  - Computes SHA-256 hashes of `styles.css` and `app.js` at runtime to build a strict CSP without `'unsafe-inline'`.
- **`vela-updater`** (`crates/vela-updater`):
  - Checks `ludoviciphilip/vela-browser` GitHub Releases, verifies `SHA256SUMS.txt`, extracts safely, and atomically swaps the binary.

---

## 2. Multi-WebView Window Geometry & Airspace Handling

Vela renders two layers inside a single `tao::Window`:
1. **Shell WebView** (background/frame): hosts the tab strip, sidebar, toolbar, omnibox, modals, and toasts.
2. **Child WebViews** (one per `Active`/`Warm` tab): positioned directly over the content area using `ViewportRect`.

### Linux (Wayland & X11) vs Windows / macOS

- **Linux (`#[cfg(target_os = "linux")]`):** `wry::WebViewBuilder::build_as_child` only supports X11. To support both **Wayland and X11**, `WryEngine` retrieves `window.default_vbox()`, packs a `gtk::Fixed` container inside it, and spawns both the Shell WebView and all tab WebViews via `WebViewBuilderExtUnix::build_gtk(&fixed)` with `.with_bounds(...)`.
- **Windows & macOS:** `WryEngine` uses `WebViewBuilder::build_as_child(&window)` with `.with_bounds(...)`.

### Synchronized Dimensions

`vela-core/src/layout.rs` and `crates/vela-ui/assets/styles.css` share identical constants:
- `TOOLBAR_HEIGHT = 44.0` (`--toolbar-h: 44px`)
- `TABBAR_HEIGHT = 38.0` (`--tabbar-h: 38px`)
- `SIDEBAR_WIDTH = 240.0` (`--sidebar-w: 240px`)

| Layout Mode | `x` | `y` | `width` | `height` |
| :--- | :--- | :--- | :--- | :--- |
| **Vertical (sidebar open)** | `240` | `44` | `W - 240` | `H - 44` |
| **Vertical (sidebar collapsed)** | `0` | `44` | `W` | `H - 44` |
| **Horizontal** | `0` | `82` | `W` | `H - 82` |

### Airspace Problem Solution

Native child WebViews always paint above the Shell WebView's HTML layer. Whenever the UI opens any modal overlay (Command Palette, Profile Manager, Settings), it maintains an `overlayStack` and sends `UiCommand::SetOverlayOpen { open: true }` on `0 -> 1` (hiding the active tab WebView) and `open: false` on `1 -> 0` (restoring bounds and visibility).

---

## 3. Tab Lifecycle & Memory Savings

```text
  [Active] ──(switch away)──▶ [Warm { last_active }] ──(idle timeout OR LRU cap)──▶ [Hibernated { snapshot }]
     ▲                                 │                                                    │
     └──────────(activate)─────────────┘                                                    │
     ▲                                                                                      │
     └────────────────────(activate: recreate child WebView from snapshot)──────────────────┘
```

- **Active:** Visible child WebView (`set_tab_visible(..., true)`).
- **Warm:** Hidden background WebView (`set_tab_visible(..., false)`), kept alive up to `idle_timeout_secs` (default `300s`, `0` disables timeout) and `max_warm_tabs` (default `4` via LRU).
- **Hibernated:** Child WebView is destroyed (`destroy_tab_webview`), freeing renderer memory while preserving `{ url, title, scroll_y }`.
- **Protections:** `pinned` tabs and tabs matching `hibernation_whitelist` are never auto-hibernated or batch-hibernated (`Ctrl+Shift+H`).
- **Lazy Session Restore:** On startup or profile switch, `TabManager::restore_session_tabs` marks only the active tab as `Active` (creating 1 WebView) and loads every other restored tab directly in `Hibernated`.

---

## 4. Storage Schema (`ProfileDb`)

Each profile stores its SQLite database at `<profile_dir>/vela.db` with `PRAGMA journal_mode = WAL;`, `PRAGMA busy_timeout = 5000;`, and `PRAGMA foreign_keys = ON;`:

- `session_tabs (position, url, title, pinned, is_active)`
- `history (id, url UNIQUE, title, visit_count, last_visited)`
- `history_fts` (`VIRTUAL TABLE USING fts5(title, url, content='history', content_rowid='id')` kept in sync via `AFTER INSERT` / `DELETE` / `UPDATE` triggers)
- `bookmarks (id, url UNIQUE, title, folder, created_at)`
- `settings (key PRIMARY KEY, value)`

---

## 5. Auto-Update Pipeline

1. `.github/workflows/release.yml` builds release binaries on every `v*` tag for Linux (`vela-linux-x86_64.tar.gz`), macOS (`vela-macos-aarch64.tar.gz`), and Windows (`vela-windows-x86_64.zip`), producing per-asset `.sha256` files and a consolidated `SHA256SUMS.txt`.
2. On startup (if `auto_check_updates` is enabled) or on demand via Settings, `vela-updater` queries `https://api.github.com/repos/ludoviciphilip/vela-browser/releases/latest` in a background thread.
3. When the user clicks **Download and install**, `vela-updater` downloads `SHA256SUMS.txt` and the platform archive, validates the SHA-256 digest, extracts only the target binary inside a `0700` `TempDir`, swaps the executable, and cleans up `<exe>.old` on the next launch.
