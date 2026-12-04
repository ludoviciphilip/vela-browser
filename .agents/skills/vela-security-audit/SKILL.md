---
name: vela-security-audit
description: Security audit checklist and automated verification commands for Vela Browser covering XSS/CSP, IPC bounds, URL policy, Unix profile isolation, read-only browser import, and updater integrity.
---

# Vela Security Audit Skill

Run this audit before merging PRs or after modifying IPC, UI assets, storage, browser import, WebView handlers, or the auto-updater.

## 1. Automated Static Checks

Run these `rg` checks from the repository root:

```bash
# 1. Zero XSS sinks or inline handlers in Shell UI
rg -n "innerHTML|outerHTML|insertAdjacentHTML|document\.write|eval\(|new Function|on\w+=" crates/vela-ui/assets/

# 2. Zero unsafe CSP directives in Shell UI
rg -n "unsafe-inline|unsafe-eval" crates/vela-ui/

# 3. Ensure only encode_core_event_script builds JS calls from Rust
rg -n "evaluate_script|evaluate_shell_script" crates/ src/

# 4. Ensure importer never references credential/cookie stores
rg -n "Login Data|Cookies|os_crypt|logins\.json|key4\.db|cookies\.sqlite|cert9\.db" crates/vela-import/
```

All four searches should return **zero** unexpected matches (only test assertions in `crates/vela-ui/src/lib.rs` mention forbidden sink names).

## 2. Manual Invariant Verification

1. **Profile Isolation (`crates/vela-storage/src/`):**
   - `validate_profile_id` enforces `^[a-zA-Z0-9_-]{1,64}$`.
   - Directories use `0o700`, `profiles.json` and SQLite files (+ `-wal`/`-shm`) use `0o600`.
   - Every query uses parameterized bindings; FTS5 tokens are quoted safely.
   - `WryEngine` creates one `WebContext` per `ProfileId`.
2. **URL & WebView Boundary (`crates/vela-core/src/url_policy.rs`, `crates/vela-engine/src/lib.rs`):**
   - `url::Url::parse` is used canonically; control chars and `\0` are rejected.
   - `shell_webview` attaches `with_ipc_handler`, denies `new_window_req`, and restricts navigation to `about:blank`.
   - Tab child WebViews have **no** IPC handler, deny popups (opening validated URLs as new tabs via `AppEvent::OpenUrlInNewTab`), and restrict web content navigation to `http`, `https`, and `about:blank`.
3. **Importer (`crates/vela-import/src/`):**
   - Rejects `..`, symlinks, and absolute paths when `IsRelative=1`; verifies `canonicalize().starts_with(&canonical_root)`.
   - Copies DBs to a `0700` `TempDir` and opens with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`.
4. **Updater (`crates/vela-updater/src/lib.rs`):**
   - Enforces `https://` and GitHub host allowlist.
   - Verifies SHA-256 before archive extraction and checks archive entries against path traversal (`..` / root).

## 3. Run Security Unit Tests

```bash
cargo test --workspace
```
