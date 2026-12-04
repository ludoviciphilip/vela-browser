---
name: vela-ui-development
description: Standards and workflow for modifying Vela Browser's zero-bundler vanilla HTML/CSS/JS Shell UI in crates/vela-ui while preserving layout sync, themes, keyboard shortcuts, and strict SHA-256 CSP.
---

# Vela UI Development Skill

Use this skill whenever editing `crates/vela-ui/src/lib.rs` or `crates/vela-ui/assets/` (`index.html`, `styles.css`, `app.js`).

## 1. Zero-Bundler Embedded Shell

- `crates/vela-ui/src/lib.rs` embeds `index.html`, `styles.css`, and `app.js` using `include_str!`.
- `build_shell_html()` computes SHA-256 Base64 digests of `styles.css` and `app.js` and injects them into `<meta http-equiv="Content-Security-Policy">`.
- Keep `<style>{{STYLES}}</style>` and `<script>{{SCRIPT}}</script>` exact placeholders; never add additional `<style>` or `<script>` tags or inline `style="..."` attributes that violate CSP. (Setting `element.style.*` via JS DOM APIs is allowed, e.g., `--accent` and swatch colors validated with `isValidHexColor`.)

## 2. CSS Tokens & Themes

- **Critical geometry tokens (must match `vela-core/src/layout.rs`):**
  - `--toolbar-h: 44px`
  - `--tabbar-h: 38px`
  - `--sidebar-w: 240px`
- **Built-in themes (`data-theme` on `<html>`):**
  - `vela-dark` (`ThemeKind::VelaDark`)
  - `vela-light` (`ThemeKind::VelaLight`)
  - `midnight` (`ThemeKind::Midnight`)
  - `nord` (`ThemeKind::Nord`)
- Dynamic per-profile accent color is applied via `document.documentElement.style.setProperty("--accent", hex)` after validating with `isValidHexColor`.

## 3. Safe DOM Construction Rules

- **Strictly forbidden:** `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval`, `new Function`, and `on*=` HTML attributes.
- **Required:** `document.createElement`, `document.createElementNS` (for `16x16` inline SVGs), `.textContent`, `replaceChildren(...)`, and `addEventListener`.

## 4. Overlay Stack (Airspace Problem)

- Always open/close modals through `openOverlay(id)` and `closeOverlay(id)` so `state.overlayStack` accurately emits `{ type: "set_overlay_open", open: true }` on `0 -> 1` and `open: false` on `1 -> 0`.
- Support `Escape` closing only the top overlay on the stack.

## 5. Verification

```bash
node --check crates/vela-ui/assets/app.js
cargo test -p vela-ui
cargo clippy --workspace --all-targets -- -D warnings
```
