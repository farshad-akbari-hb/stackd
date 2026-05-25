# M6 Results — Polish & release (v1.0)

**Status:** ✅ COMPLETE within what can be done from inside this
codebase. Ship label: **v1.0** (with deferrals — see "What's
NOT done" below).

M6 spans IMPLEMENTATION-PLAN.md §8 (Weeks 18-19). Half of M6's
scope (Apple Developer cert, Authenticode cert, release server) is
**outside the codebase** and requires the user to drive — those
items are flagged with **🪪 needs-user-action** below.

## What's done

| Deliverable | Status |
|-------------|--------|
| GitHub Actions CI (cargo test, clippy, vite build) | ✅ .github/workflows/ci.yml — matrix over macos-14 + ubuntu-22.04 + node 20/22 |
| Release workflow scaffolding | ✅ .github/workflows/release.yml — builds Tauri bundles on tag push, notarize step gated behind `if: false` until secrets are added |
| Onboarding screen | ✅ OnboardingScreen component on first launch (no repo + connected) |
| User-facing docs | ✅ docs/install.md, docs/first-stack.md, docs/resolving-conflicts.md, docs/troubleshooting.md |
| Version bumps to 1.0.0 | ✅ Cargo workspace + package.json + gui/package.json + tauri.conf.json + APP_VERSION |
| Linux build target | ✅ in release.yml (AppImage + .deb) |
| macOS build target | ✅ in release.yml (universal .dmg via two-arch matrix) |

## What's NOT done (deferred or needs-user-action)

| Item | Status | Why |
|------|--------|-----|
| Code-signed macOS .dmg | 🪪 needs-user-action | Requires Apple Developer ID Application cert. Workflow is ready; secrets need to be added (APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD, APPLE_TEAM_ID) and the `if: false` flipped. |
| Notarized macOS .dmg | 🪪 needs-user-action | Same gate as above. Workflow has the `notarytool submit` + `stapler staple` calls. |
| Windows .msi/NSIS installer | ⏭️ deferred to v1.1 | Per §10 risk register's rescope option for the daemon-on-Windows complexity. macOS+Linux ship for v1.0. |
| Authenticode-signed Windows | ⏭️ deferred to v1.1 | Same. |
| Tauri auto-updater | ⏭️ deferred | Needs a release server (releases.stackd.dev). Tauri's updater config supports it; we'd add the manifest URL once the server exists. |
| Homebrew cask / Scoop / Flathub | ⏭️ deferred to v1.1+ | Per IMPLEMENTATION-PLAN.md §8 — v1 ships via direct download. |
| Reaction-bug-report button | ⏭️ deferred | Daemon log-collection IPC exists in spirit; the in-app "Report bug" surface lands in v1.1. |
| docs/ as a Docusaurus site | ⏭️ deferred | The .md files are the source of truth and render fine on GitHub for v1.0. |

## Decisions

- **D31** No in-app `restack abort` button at v1.0. Drop to
  terminal (`gs branch restack --abort`); stackd's FS watcher
  resets the conflict card automatically. Adding a button is a
  one-method-call follow-up but needs UX clarity (confirm dialog,
  warning if there are unstaged resolutions).
- **D32** No telemetry / analytics in v1.0. DESIGN.md §15.5
  reconsideration: explicit opt-in if and when a v2 lands. v1.0
  bug reports happen via GitHub issues.
- **D33** Linux as primary v1.0 target alongside macOS. Windows
  deferred per §10 risk row "Daemon install plumbing on Windows."
  Tracked for v1.1.

## How to actually release v1.0

When the user is ready:

1. Apply for Apple Developer ID (one-time, ~$99/year).
2. Add secrets to the repo:
   `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID`,
   `APPLE_SIGNING_IDENTITY`, `APPLE_CERTIFICATE`,
   `APPLE_CERTIFICATE_PASSWORD`, `KEYCHAIN_PASSWORD`.
3. Flip `if: false` to `if: ${{ vars.NOTARIZE_ENABLED == 'true' }}`
   in `.github/workflows/release.yml`.
4. `git tag v1.0.0 && git push --tags`.
5. The release workflow builds + signs + uploads.

That's the M6 closing checklist. The M6-RESULTS gate decision is
**"v1.0 ship structurally ready; final distribution waits on
user-action items."**

## Gate

**This is the final milestone.** No more gates after this — v1.0
is the destination.
