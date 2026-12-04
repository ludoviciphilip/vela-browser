# IPC Protocol Reference

All communication between the **Shell UI** (`crates/vela-ui`) and the **Rust Core** (`crates/vela-core` / `src/main.rs`) flows over `wry`'s IPC channel using strongly typed JSON messages defined in [`crates/vela-core/src/ipc.rs`](../crates/vela-core/src/ipc.rs).

---

## Transport & Limits

- **UI → Rust:** `window.ipc.postMessage(JSON.stringify(command))`
- **Rust → UI:** `encode_core_event_script(&event)` serializes via `serde_json::to_string`, escapes `\u{2028}` and `\u{2029}`, and calls `window.__velaOnEvent(payload)`.
- **Limits enforced in `parse_ui_command`:**
  - `MAX_IPC_BYTES`: `64 * 1024` (64 KiB)
  - `MAX_URL_BYTES`: `8192`
  - `MAX_QUERY_BYTES`: `2048`
  - `MAX_NAME_BYTES`: `128`
  - `MAX_PROFILE_ID_BYTES`: `64`
- All `UiCommand` variants use `#[serde(deny_unknown_fields)]` and reject any string containing control characters (`char::is_control`).

---

## `UiCommand` (UI → Rust)

Tagged by `"type"` in `snake_case`:

| Type | Payload Fields | Description |
| :--- | :--- | :--- |
| `ready` | — | Sent once when Shell DOM finishes loading; triggers initial `state_sync`, `update_status`, and optional auto-update check. |
| `new_tab` | `url: string \| null` | Opens a new tab (`vela://newtab` if `null`) and makes it active. |
| `activate_tab` | `id: number` | Switches to `id`, waking its WebView if hibernated. |
| `close_tab` | `id: number` | Closes `id` unless pinned (pinned tabs emit a protective toast). |
| `toggle_pin` | `id: number` | Pins or unpins tab `id`. |
| `hibernate_tab` | `id: number` | Manually hibernates inactive tab `id` and destroys its WebView. |
| `hibernate_inactive` | — | Hibernates all unprotected `Warm` tabs and reports the count via toast. |
| `toggle_whitelist_domain` | `domain: string` | Adds or removes a normalized domain from `hibernation_whitelist`. |
| `navigate` | `url_or_query: string` | Normalizes and validates URL or search query, then navigates the active tab. |
| `go_back` | — | Navigates back in the active tab WebView. |
| `go_forward` | — | Navigates forward in the active tab WebView. |
| `reload` | — | Reloads the active tab (waking it first if hibernated). |
| `toggle_bookmark` | — | Toggles bookmark state for the active tab's current URL. |
| `set_layout` | `mode: "vertical" \| "horizontal"` | Switches shell tab strip layout and updates `ViewportRect`. |
| `toggle_sidebar` | — | Collapses or expands the vertical sidebar and updates `ViewportRect`. |
| `set_overlay_open` | `open: bool` | Hides (`true`) or restores (`false`) the active child WebView to prevent airspace occlusion. |
| `search` | `query: string` | Searches open tabs + SQLite bookmarks + FTS5 history (`search_results`). |
| `switch_profile` | `id: string` | Persists current session, destroys old WebViews, switches DB/WebContext, and restores target profile lazily. |
| `create_profile` | `name: string`, `accent_color: string`, `theme: ThemeKind` | Creates a new isolated profile. |
| `delete_profile` | `id: string` | Deletes profile `id` (cannot delete the last remaining profile). |
| `update_settings` | `settings: ProfileSettings` | Validates and persists settings for the active profile. |
| `detect_external_profiles` | — | Scans local Chrome, Chromium, Brave, Edge, and Firefox installations. |
| `import_external_profile` | `detected_id: string`, `mode: "new_profile" \| "merge_current"`, `new_profile_name: string \| null`, `import_bookmarks: bool`, `import_history: bool` | Imports bookmarks/history from a detected profile by opaque `detected_id`. |
| `check_for_updates` | — | Triggers a background check against GitHub Releases. |
| `install_update` | — | Downloads, verifies SHA-256, and stages/installs the pending release. |
| `add_home_shortcut` | `title: string`, `url: string` | Adds a customizable shortcut tile (`http`/`https`) to the active profile's home screen (`MAX_HOME_SHORTCUTS = 24`). |
| `update_home_shortcut` | `id: string`, `title: string`, `url: string` | Updates an existing home shortcut's title and validated URL. |
| `remove_home_shortcut` | `id: string` | Removes a shortcut from the active profile's home screen. |

---

## `CoreEvent` (Rust → UI)

Tagged by `"type"` in `snake_case`:

| Type | Payload Fields | Description |
| :--- | :--- | :--- |
| `state_sync` | `snapshot: BrowserSnapshot` | Full UI snapshot (active profile, all profiles, settings, tab list, active tab ID, lifecycle counts). |
| `tab_updated` | `tab: TabView` | Incremental update for a single tab (title, URL, loading, bookmark state). |
| `search_results` | `query: string`, `items: SearchItem[]` | Ranked search matches (`open_tab`, `bookmark`, `history`). |
| `external_profiles_detected` | `profiles: DetectedBrowserProfile[]` | List of discovered external browser profiles with opaque IDs. |
| `import_completed` | `summary: ImportSummary` | Counts of imported bookmarks and history items plus target profile metadata. |
| `update_status` | `state: UpdateState` | Current updater state (`idle`, `checking`, `up_to_date`, `available`, `installing`, `installed`, `error`). |
| `toast` | `message: string`, `is_error: bool` | Transient user notification. |
| `shortcut_triggered` | `action: string` | Global keyboard shortcut forwarded when `tao` captures focus outside the Shell WebView. |

---

## Key Shared Enums

- **`ThemeKind`:** `"vela_dark"`, `"vela_light"`, `"midnight"`, `"nord"`
- **`SearchEngine`:** `"google"` (default), `"duck_duck_go"`, `"brave"`, `"startpage"`
- **`HomeShortcut`:** `{ id: string, title: string, url: string }` (stored in `ProfileSettings.home_shortcuts`, max 24)
- **`SourceBrowserKind`:** `"chrome"`, `"chromium"`, `"brave"`, `"edge"`, `"firefox"`
- **`TabLifecycleKind`:** `"active"`, `"warm"`, `"hibernated"`
