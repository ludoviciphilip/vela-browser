# CLAUDE.md — Project Instructions for Claude / Hermes

Read **[AGENTS.md](AGENTS.md)** first — it is the single source of truth for Vela Browser's architecture, crate boundaries, invariants, and verification commands.

## Quick Orientation

- **Project:** Vela Browser (`ludoviciphilip/vela-browser`), a fast, low-RAM cross-platform Rust web browser (`tao` + `wry` + SQLite).
- **Language:** Write all code, comments, documentation, and commit messages in **English**.
- **Deep-dive docs:**
  - [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
  - [docs/IPC_PROTOCOL.md](docs/IPC_PROTOCOL.md)
  - [docs/SECURITY.md](docs/SECURITY.md)
  - [docs/ROADMAP.md](docs/ROADMAP.md)
- **Task-specific skills (`.agents/skills/`):**
  - `.agents/skills/vela-architecture/SKILL.md`
  - `.agents/skills/vela-security-audit/SKILL.md`
  - `.agents/skills/vela-ui-development/SKILL.md`
  - `.agents/skills/vela-release/SKILL.md`

## Golden Rules

1. **Never break Linux Wayland support:** keep `gtk::Fixed` + `build_gtk` in `crates/vela-engine/src/lib.rs`.
2. **Never break the Shell UI CSP or XSS boundary:** zero `innerHTML`/`eval`/inline handlers in `crates/vela-ui/assets/`; keep `OverlayStack` (`set_overlay_open`) intact.
3. **Keep IPC & layout synchronized:** any change to `crates/vela-core/src/ipc.rs` or `layout.rs` must be mirrored in `src/main.rs` and `crates/vela-ui/assets/`.
4. **Always run before concluding:**
   ```bash
   node --check crates/vela-ui/assets/app.js
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
