# Security Architecture

Vela Browser enforces defense-in-depth across six core security boundaries.

---

## 1. Profile & Filesystem Isolation (`vela-storage`)

- **Strict `ProfileId` allowlist:** Only `^[a-zA-Z0-9_-]{1,64}$` is permitted (`validate_profile_id`), rejecting `.`, `..`, `/`, `\`, and `\0`.
- **Unix permissions:** Profile directories and `TempDir` staging folders are created with mode `0700`. `profiles.json`, `vela.db`, and SQLite `-wal`/`-shm` sidecars are enforced to mode `0600`.
- **Symlink protection:** Directory and file helpers inspect `fs::symlink_metadata` and fail closed if a symlink is encountered.
- **Per-profile `WebContext`:** `WryEngine` instantiates a dedicated `wry::WebContext` per `ProfileId` pointing to `<profile_dir>/webview`. Cookies, cache, and local storage never bleed across profiles.
- **Parameterized SQL:** Every query in `ProfileDb` uses bound parameters (`params![...]`), `LIKE` wildcards are escaped (`escape_like`), and FTS5 queries are sanitized into quoted prefix tokens.

---

## 2. Canonical URL Policy (`vela-core::url_policy` & `vela-engine`)

- Every URL from the Omnibox, WebView navigation handlers, `window.open` popups, and external browser imports is parsed canonically with `url::Url::parse` (never raw `starts_with` checks).
- Control characters and `\0` are rejected before parsing.
- **Omnibox / Internal:** Allows `https://`, `http://`, `about:blank`, and explicitly allowlisted internal routes (`vela://home`, `vela://newtab`, `vela://settings`).
- **Web Content Navigations & Popups (`WryEngine`):** Restricted strictly to `http://`, `https://`, and `about:blank` (`is_allowed_web_content_url`), preventing external web pages from navigating or popping up `vela://` routes.
- **Blocked everywhere:** `javascript:`, `vbscript:`, `data:`, `blob:`, `file://`, `chrome://`, `edge://`, `moz-extension://`, `about:config`, and unknown schemes.

---

## 3. Strict IPC Boundary (`vela-core::ipc`)

- `with_ipc_handler` is attached **exclusively** to the Shell WebView; untrusted content tabs have no IPC channel to Rust.
- `parse_ui_command` enforces a `64 KiB` maximum payload before JSON deserialization, `#[serde(deny_unknown_fields)]`, per-field byte caps, and zero control characters.
- Rust-to-UI events go strictly through `encode_core_event_script`, which serializes via `serde_json::to_string` and escapes Unicode line separators (`U+2028` and `U+2029`) before passing to `window.__velaOnEvent(...)`.

---

## 4. Shell UI XSS Prevention & SHA-256 CSP (`crates/vela-ui`)

- **Strict Content Security Policy:** `build_shell_html()` computes the exact Base64-encoded SHA-256 digest of `assets/styles.css` and `assets/app.js` at runtime and injects:
  ```text
  default-src 'none'; script-src 'sha256-...'; style-src 'sha256-...'; img-src 'none'; connect-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none';
  ```
- Neither `'unsafe-inline'` nor `'unsafe-eval'` is used.
- **Zero HTML/JS sinks:** `assets/app.js` never uses `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval`, `new Function`, or inline `on*=` attributes. All dynamic text (page titles, URLs, profile names, history, bookmarks, release notes) is written exclusively via `.textContent` and safe DOM/SVG node creation.

---

## 5. Safe External Browser Import (`vela-import`)

- **Path traversal defense:** Profile paths read from Chrome `Local State` or Firefox `profiles.ini` reject `..`, symlinks, and absolute paths when `IsRelative=1`, and must pass `canonical_target.starts_with(&canonical_root)`.
- **Read-only temporary copies:** `History`, `Bookmarks`, and `places.sqlite` (plus `-wal`/`-shm` when present) are copied with size limits into a `0700` `tempfile::TempDir` and opened with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`. Source browser files are never locked or modified.
- **Secret minimization:** Vela never reads, copies, or decrypts `Login Data`, `Cookies`, `os_crypt.encrypted_key`, `logins.json`, `key4.db`, `cookies.sqlite`, or `cert9.db`. Imported URLs are filtered through `is_allowed_import_url` (`http`/`https` only).

---

## 6. Verified Auto-Updates (`vela-updater`)

- Update metadata and release assets are restricted to `https://` URLs on official GitHub hosts (`api.github.com`, `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`).
- Downloads are bounded (`256 KiB` for checksums, `150 MiB` for archives) and verified against `SHA256SUMS.txt` / `<asset>.sha256` before extraction.
- Archive extraction validates every path entry against `..` and absolute paths (anti zip-slip) and extracts only the target `vela` / `vela.exe` binary.
