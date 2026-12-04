# Contributing to Vela Browser

Thank you for contributing to **Vela Browser**! Please read the architecture and security invariants before opening a pull request.

## Prerequisites

- **Rust** stable toolchain (with `rustfmt` and `clippy`)
- **Node.js** (optional, used to syntax-check `crates/vela-ui/assets/app.js` with `node --check`)
- **Linux dependencies:** `libgtk-3-dev` and `libwebkit2gtk-4.1-dev` (or distro equivalents)

## Development Workflow

1. Fork or branch from `main`.
2. Make focused changes inside the appropriate crate:
   - `crates/vela-core` — Pure state machines, layout math, URL policy, IPC types
   - `crates/vela-storage` — SQLite WAL/FTS5 persistence and `profiles.json` registry
   - `crates/vela-import` — External browser discovery and read-only SQLite/JSON import
   - `crates/vela-engine` — Cross-platform `wry`/`tao` WebView abstraction
   - `crates/vela-ui` — Vanilla HTML/CSS/JS Shell UI with SHA-256 CSP
   - `crates/vela-updater` — GitHub Releases auto-updater with SHA-256 verification
   - `src/main.rs` — Event loop orchestration
3. Review [AGENTS.md](AGENTS.md) and [docs/SECURITY.md](docs/SECURITY.md) to ensure no invariants are violated.

## Required Local Checks

All checks below run in CI (`.github/workflows/ci.yml`) across Linux, macOS, and Windows:

```bash
node --check crates/vela-ui/assets/app.js
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Commit Style

Use concise Conventional Commits in English:
- `feat: ...` for new features
- `fix: ...` for bug fixes
- `sec: ...` for security hardening
- `docs: ...` for documentation and skills
- `chore: ...` for CI, dependencies, and maintenance

## Creating a Release

Releases are built and published automatically by `.github/workflows/release.yml` when pushing a semantic version tag (`vX.Y.Z`). See `.agents/skills/vela-release/SKILL.md` for the full checklist.
