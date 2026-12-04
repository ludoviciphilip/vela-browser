---
name: vela-release
description: Checklist for preparing, tagging, and verifying a new Vela Browser release via GitHub Actions and confirming compatibility with the built-in vela-updater client.
---

# Vela Release Skill

Use this skill when bumping the version and publishing a new release of Vela Browser on GitHub.

## 1. Pre-Release Checks

1. Verify `[workspace.package].version` in `Cargo.toml` matches the target semver `X.Y.Z` (all crates inherit `version.workspace = true`, so `vela-updater::CURRENT_VERSION` automatically picks it up).
2. Ensure `GITHUB_OWNER` (`ludoviciphilip`) and `GITHUB_REPO` (`vela-browser`) in `crates/vela-updater/src/lib.rs` match the repository.
3. Run full local verification:
   ```bash
   node --check crates/vela-ui/assets/app.js
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
4. Update `Cargo.lock` if dependencies changed (`cargo check --workspace`).

## 2. Tagging & Triggering `.github/workflows/release.yml`

Commit all changes on `main`, then create and push an annotated or lightweight `vX.Y.Z` tag:

```bash
git push origin main
git tag vX.Y.Z
git push origin vX.Y.Z
```

## 3. Verifying Published Release Assets

Monitor the workflow run:

```bash
gh run list --limit 5
gh run watch <run-id>
```

Once complete, confirm the GitHub Release contains the exact asset names expected by `crates/vela-updater/src/lib.rs`:
- `vela-linux-x86_64.tar.gz` + `.sha256`
- `vela-macos-aarch64.tar.gz` + `.sha256`
- `vela-windows-x86_64.zip` + `.sha256`
- `SHA256SUMS.txt` (containing lowercase 64-char hex digests matching each archive)

Verify via:
```bash
gh release view vX.Y.Z
```
