# Vela Browser

[![CI](https://github.com/ludoviciphilip/vela-browser/actions/workflows/ci.yml/badge.svg)](https://github.com/ludoviciphilip/vela-browser/actions/workflows/ci.yml)
[![Release](https://github.com/ludoviciphilip/vela-browser/actions/workflows/release.yml/badge.svg)](https://github.com/ludoviciphilip/vela-browser/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

A fast, lightweight, cross-platform native web browser written in **Rust** (`tao` + `wry` + SQLite), built to eliminate the memory and CPU bloat of modern browsers without sacrificing visual polish or daily-driver ergonomics.

## Priorities

1. **Performance** — Native Rust core, instant startup via lazy session restore, and SQLite FTS5 search.
2. **Low Memory & CPU Footprint** — Aggressive tab hibernation (`Active` → `Warm` → `Hibernated`) that destroys background WebViews and frees RAM down to metadata.
3. **Beauty & Customization** — Dual switchable layout (Arc/Zen-style vertical sidebar or classic horizontal tab strip), 4 built-in themes (`Vela Dark`, `Vela Light`, `Midnight`, `Nord`), and per-profile accent colors.
4. **Cross-Browser Compatibility** — Automatic profile discovery and safe read-only import of bookmarks and history from **Chrome, Chromium, Brave, Microsoft Edge, and Mozilla Firefox**.

---

## Key Features

- **Smart Tab Hibernation:** Dual-policy memory manager combining an idle timeout and an LRU cap on background `Warm` tabs, while protecting `pinned` tabs and user-whitelisted domains.
- **Lazy Session Restore:** Reopening a profile with dozens of tabs creates only **one** WebView for the active tab; all other tabs stay `Hibernated` until clicked.
- **Isolated Multi-Profile Architecture:** Each profile gets its own `0700` directory, `WebContext` (cookies/storage/cache), and SQLite WAL database.
- **One-Click Browser Import:** Detects local Chrome/Chromium/Brave/Edge (`Local State`) and Firefox (`profiles.ini`) profiles, allowing you to import into a brand-new Vela profile or merge into your active profile.
- **Command Palette (`Ctrl+K`):** Instant unified search across open tabs, bookmarks, and FTS5 browsing history.
- **Verified Auto-Updates:** Checks GitHub Releases (`ludoviciphilip/vela-browser`), verifies `SHA256SUMS.txt`, protects archive extraction against path traversal, and safely replaces the binary.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+T` | Open a new tab |
| `Ctrl+W` | Close active tab (pinned tabs are protected) |
| `Ctrl+L` | Focus and select the address bar |
| `Ctrl+R` | Reload active tab (wakes it if hibernated) |
| `Ctrl+B` | Toggle/collapse vertical sidebar |
| `Ctrl+K` | Open Command Palette |
| `Ctrl+Shift+M` | Open Profile Manager & Browser Importer |
| `Ctrl+Shift+H` | Hibernate all unprotected inactive tabs |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Cycle to next / previous tab |
| `Escape` | Close top modal overlay or blur address bar |

---

## Building from Source

### System Dependencies

- **Linux (Ubuntu / Debian):**
  ```bash
  sudo apt-get update && sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev
  ```
- **Linux (Arch):**
  ```bash
  sudo pacman -S gtk3 webkit2gtk-4.1
  ```
- **macOS & Windows:** Uses the OS-provided WebView runtime (`WKWebView` on macOS, `WebView2` on Windows).

### Build, Test & Run

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release
```

---

## Documentation

- [Architecture Overview](docs/ARCHITECTURE.md) — Workspace crates, multi-WebView Linux Wayland/X11 layout, hibernation lifecycle, and SQLite schema.
- [IPC Protocol Reference](docs/IPC_PROTOCOL.md) — Typed `UiCommand` / `CoreEvent` contract and payload bounds.
- [Security Architecture](docs/SECURITY.md) — Profile isolation, canonical URL policy, strict SHA-256 CSP, read-only browser import, and verified updates.
- [Roadmap](docs/ROADMAP.md) — Implemented scope (`v0.1.0`) and upcoming milestones.
- [Contributing Guide](CONTRIBUTING.md) — Local checks, commit conventions, and release workflow.
- [Agent Collaboration Guide](AGENTS.md) (and [CLAUDE.md](CLAUDE.md)) — Invariants, crate boundaries, and reusable skills in `.agents/skills/`.

## License

Licensed under the [MIT License](LICENSE).
