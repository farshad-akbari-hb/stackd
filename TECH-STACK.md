# stackd — Tech Stack Decisions

Concrete library / framework picks with reasoning. Decisions marked
**[locked]** are firm; **[tentative]** are best-guess pending spike;
**[deferred]** decide later.

---

## 1. Desktop framework — Tauri 2 [locked]

### Comparison

| Criterion              | Tauri 2                                       | Electron                                  |
|------------------------|-----------------------------------------------|-------------------------------------------|
| Bundle size            | ~5-15 MB                                      | ~100-150 MB                               |
| Memory footprint       | ~50-80 MB                                     | ~200-400 MB                               |
| Backend language       | Rust                                          | Node.js                                   |
| Native integrations    | Native APIs via Rust crates                   | Via Node + N-API                          |
| UI rendering           | OS webview (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) | Bundled Chromium |
| Auto-update            | Built-in updater                              | electron-updater (3rd party)              |
| IPC                    | Rust ↔ JS commands + events                   | IPC main↔renderer                         |
| Code-signing tooling   | `tauri build --target` + bundler              | electron-builder                          |
| Maturity               | 2.x stable; smaller ecosystem                 | Mature; huge ecosystem                    |
| Cross-platform builds  | Cross-compilation imperfect on macOS targets  | electron-builder handles well             |

### Why Tauri 2 for stackd

- We need a **Rust backend regardless** (the daemon is Rust). Keeping the
  Tauri shell also in Rust avoids a Node ↔ Rust bridge in two places.
- The UI is not rendering-intensive; bundled Chromium's main differentiator
  (consistent rendering) doesn't matter for a stack-view + diff app.
- WebView2 / WKWebView are good enough for Monaco editor (confirmed by VS
  Code's web build using the same engines).
- Smaller bundle = faster iteration cycles, easier auto-update payloads,
  lower friction for teammates installing.

### What to watch

- macOS WebKit's PDF/clipboard/font behaviors occasionally diverge from
  Chromium. If we hit a rendering edge case in Monaco, that's a v1.1 fix
  not a v1 blocker.
- Tauri's IPC throughput is fine for our event rates (~10/s peak). If we
  ever stream raw bytes (e.g. very large diff payloads), measure first.

---

## 2. Frontend stack [locked]

### React 19 + TypeScript [locked]

React 19 (stable as of late 2024). What we get over React 18 that matters
for stackd:

- **React Compiler.** Automatic memoization — we drop almost all
  `useMemo` / `useCallback` boilerplate. Our component tree (stack rows,
  diff lines, comment threads) re-renders frequently as daemon events
  arrive; the compiler keeps that cheap without manual memo gymnastics.
- **`use()` hook for async data.** Cleaner suspense boundaries when we
  fetch PR details on row click.
- **Actions / `useActionState`.** Useful for form-like flows (submit
  review, post comment) — gives us pending/error states without
  hand-rolled reducers.
- **Improved hydration.** Not relevant — we're not SSR.

Server components: not used. Desktop app, no Node server.

### Build tool: Vite [locked]

- Default from Tauri's `pnpm create tauri-app`.
- Fast HMR — matters during M0 iteration on the merge editor.
- Native ESM, no Webpack tax.
- We rely on the Vite + Tauri integration as-shipped; no custom config
  beyond path aliases (`@/*`) and shadcn's defaults.

### UI primitives: shadcn/ui [locked]

Not a library — a **CLI + component registry**. Run `npx shadcn add
button` and the component source is copied into `src/components/ui/`,
ours to modify. Built on Radix UI primitives + Tailwind, so the
accessibility and headless behavior we wanted from Radix come along for
free.

**Workflow during dev:**

```bash
# Initial setup (Day 0)
pnpm dlx shadcn@latest init
# Pick: Default style, Slate base color, CSS variables yes.

# Add components as needed
pnpm dlx shadcn@latest add button dialog dropdown-menu tabs tooltip \
  popover sheet command separator scroll-area badge avatar tabs
```

Components we expect to use heavily:

- `button`, `badge`, `tabs`, `tooltip`, `dropdown-menu`, `dialog`,
  `sheet` (the merge progress slide-up panel), `command` (⌘K palette),
  `scroll-area`, `separator`, `avatar`, `resizable` (for the
  three-pane diff layout), `context-menu` (right-click on stack rows).

**Implications to know:**

- Component files are **checked into the repo**, not pulled from
  node_modules. Bigger initial diff per component, full ownership.
- Upgrades are deliberate: re-run `shadcn add <name>` and review the
  diff. We control the upgrade cadence.
- We treat `src/components/ui/` as **vendored code with light edits**
  for now — anything we'd reuse heavily gets composed at the layer above
  (`src/components/`).

### Styling: Tailwind CSS [locked]

Required by shadcn. Configured via shadcn's `init` with CSS variables for
theming. Dark mode via the `dark:` variant + a `next-themes`-equivalent
provider (`shadcn add` will pull this in if we ask).

### State: Zustand [locked]

For app state. Why not Redux Toolkit:

- Zustand is one-file, zero-boilerplate, scales to mid-size apps.
- We don't have a strong "time-travel debugging" need; React DevTools is
  enough.
- Composing multiple slices is trivial; we'll have at most ~6 stores
  (repos, current-repo, current-PR, merge-op, restack-op, UI).

Server-state from the daemon: subscribed via Tauri events into Zustand
stores. We do **not** use TanStack Query — our data model is push-based,
not pull-based.

### Styling: Tailwind CSS [locked]

- Fast UI iteration.
- No CSS-in-JS runtime cost.
- Plays well with Monaco's theming.
- Dark mode via `dark:` variants.

### Diff editor: Monaco [locked]

For normal (non-merge) diffs. Reasons:
- VS Code uses it — fonts, syntax highlighting, theming all "feel native"
  to devs.
- Built-in diff view (`monaco.editor.DiffEditor`).
- Decoration API supports inline comment widgets.
- Loaded via `@monaco-editor/react` for clean React integration.

### 3-way merge editor: TBD in spike [deferred]

Two candidates, decided during M0 (see IMPLEMENTATION-PLAN.md §2, Day 3-4):

| Candidate | License | Standalone? | Polish |
|-----------|---------|-------------|--------|
| Monaco merge editor (via `@codingame/monaco-vscode-api`) | MIT | Painful — needs VS Code services | Pixel-perfect (VS Code's own) |
| CodeMirror 6 + `@codemirror/merge` | MIT | Yes | Less polished but adequate |

Default plan: Monaco merge first; CodeMirror as fallback if Monaco merge
takes >5 days to integrate.

### Misc

- **Icons:** `lucide-react`. Tree-shakes well, consistent style.
- **Charts (if needed):** `recharts`. Probably not in v1.
- **Fuzzy search (command palette):** `fzf-for-js` or `fuse.js`. Light pick.
- **Date formatting:** `date-fns` (tree-shakable; we use 4-5 functions).

---

## 3. Backend — Rust + Tokio [locked]

### Async runtime: Tokio [locked]

Universal choice. Used by jsonrpsee, octocrab, sqlx, gitoxide async APIs.

### IPC: JSON-RPC 2.0 via `jsonrpsee` [locked]

#### Why JSON-RPC

- Bidirectional (we need server→client events).
- Schema-able via TypeScript types generated from Rust (using `ts-rs` or
  `specta`).
- Human-readable for debugging.
- jsonrpsee supports server-sent notifications natively.

#### Why not gRPC

- Cross-language type sharing is overkill here (one language pair: Rust ↔
  TS, same machine).
- Protobuf tooling is more weight than benefit.
- gRPC streaming is heavier than JSON-RPC notifications for our event rate.

#### Why not custom

- Reinventing reconnection, request/response correlation, and notification
  routing is exactly the kind of thing we don't need to spend a week on.

#### Transport

- Unix domain socket on macOS/Linux: `~/.local/share/stackd/daemon.sock`.
- Named pipe on Windows: `\\.\pipe\stackd-daemon-{username}`.
- jsonrpsee supports both via custom transports; we wrap with `tokio::net::UnixListener` /
  `tokio::net::windows::named_pipe`.

### GitHub client: `octocrab` [locked]

- Maintained, ergonomic, supports both REST and GraphQL.
- Built-in ETag handling for conditional requests (or we add a layer).
- We extend it with our own GraphQL queries for stack-specific batch fetches.

### Git operations: `gitoxide` (`gix`) [tentative]

For:
- Reading refs (`refs/heads/*` enumeration, HEAD).
- Computing diffs (between two SHAs, fast).
- Walking commit ancestry.

For operations gitoxide doesn't yet cover (or covers immaturely):
- Merges, rebases, force-pushes → **shell out to `git`**.
- Rationale: don't reimplement what `git` does; just use it.

If gitoxide turns out to be flaky for our needs, fall back to `git2-rs`
(libgit2 binding). Decided in M1.

### Git-spice: shell out [locked]

No Rust binding exists. We treat `gs` as a subprocess with structured JSON
I/O. Versions pinned in our README; we check the version at daemon startup.

### Filesystem watching: `notify` [locked]

The standard Rust FS-watch crate. Cross-platform. Debouncing via `notify-debouncer-mini`.

### Persistence: SQLite via `sqlx` [tentative]

For the journal, repo registry, audit log. `sqlx` (compile-time-checked
queries) over `rusqlite` (simpler runtime API) — the compile-time checks
catch schema drift early.

If `sqlx`'s compile-time checks become annoying for migrations, fall back
to `rusqlite`. Decision in M1.

### Misc Rust crates

- `serde` / `serde_json` — serialization. Universal.
- `thiserror` / `anyhow` — error handling. `thiserror` for library errors,
  `anyhow` for application errors at boundaries.
- `tracing` + `tracing-subscriber` — structured logging. Daemon logs go to
  `~/.local/share/stackd/logs/`.
- `uuid` — for op IDs.
- `chrono` — timestamps. (Could use `time` instead; either works.)
- `ts-rs` or `specta` — generate TS types from Rust types for IPC payloads.

---

## 4. Auth

### v1: reuse `gh` CLI auth [locked]

- Daemon shells out to `gh auth token` on startup.
- Token held in memory only, refreshed on `auth.expired` events from
  GitHub responses (401).
- No OAuth flow, no callback server, no encrypted disk storage.

### v1.5: native OAuth [deferred]

Implement when we have users who don't want `gh` installed. Standard
GitHub OAuth Device Flow (no callback server needed):
- Daemon initiates device flow → returns code to user.
- User visits `github.com/login/device`, enters code.
- Daemon polls for token; stores in OS keychain via `keyring` crate.

---

## 5. Build, sign, distribute

### CI: GitHub Actions

- Per-platform matrix: macos-14 (arm64), macos-13 (x64), ubuntu-22.04
  (x64), windows-latest (x64).
- For arm64 Linux: not v1 (defer to v1.1 once we have demand).

### Code signing

- **macOS:** Apple Developer ID Application cert. Notarize via
  `notarytool`. Universal binary (arm64 + x64) for one .dmg.
- **Windows:** Authenticode signature. SmartScreen reputation builds
  over time; if friction is too high for early adopters, ship with a
  doc'd warning rather than buying an EV cert at v1.
- **Linux:** unsigned; SHA256 published with each release.

### Distribution

- v1: GitHub Releases. Direct download.
- v1.1+: consider Homebrew cask, Scoop bucket, Flathub.

### Auto-update

- Tauri's built-in updater. Update manifest hosted at
  `releases.stackd.dev/updates.json` (or just on GitHub Pages).
- Update flow: GUI announces update → user clicks → download → daemon shut
  down → swap → daemon restart → GUI restart.

---

## 6. Testing

### Rust tests

- `cargo test` for unit tests.
- Integration tests against a fixture repo + mocked GitHub (using
  `wiremock` crate).
- Critical: an end-to-end "merge a 3-deep stack" test against a real
  ephemeral GitHub repo (created/destroyed per test run via gh CLI), gated
  by an env var so it only runs in CI with proper secrets.

### Frontend tests

- Vitest for unit tests on stores + hooks.
- Playwright for end-to-end through Tauri's dev server. Sparse: a handful
  of golden flows (open repo, render stack, click PR, see diff).

### Invariant tests (see DESIGN.md §12)

Each of INV-1 through INV-8 gets a regression test. INV-1 is a `grep` over
the merge driver source. INV-2 through INV-7 are integration tests.
INV-8 is a notify test.

---

## 7. Project layout

```
stackd/
├── Cargo.toml                 # workspace
├── package.json               # pnpm workspace root
├── pnpm-workspace.yaml
├── README.md
├── DESIGN.md
├── IMPLEMENTATION-PLAN.md
├── TECH-STACK.md
│
├── daemon/                    # stackd-daemon Rust binary
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── ipc/               # JSON-RPC server
│       ├── repos/             # repo registry
│       ├── stack/             # stack model + gs adapter
│       ├── github/            # octocrab wrapper
│       ├── merge_driver/      # FSM
│       ├── restack/           # restack op
│       ├── fs_watcher/
│       ├── journal/           # SQLite
│       ├── lock/              # GH-label lock
│       └── events/
│
├── gui/                       # Tauri shell + React app
│   ├── package.json
│   ├── src-tauri/             # Tauri Rust side (thin)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       └── daemon_client/ # IPC client
│   └── src/                   # React app
│       ├── App.tsx
│       ├── stores/            # Zustand
│       ├── components/
│       ├── views/
│       │   ├── StackView.tsx
│       │   ├── PrView.tsx
│       │   ├── MergePanel.tsx
│       │   └── RestackView.tsx
│       └── ipc/               # generated TS types from daemon
│
├── cli/                       # stackd-cli (Rust) — optional, v1.0
│   ├── Cargo.toml
│   └── src/main.rs
│
├── shared/                    # Rust crate: shared types between daemon and GUI
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── stack.rs
│       ├── pr.rs
│       ├── merge_op.rs
│       └── ipc.rs             # IPC method/event definitions
│
└── tests/                     # integration tests
    ├── fixtures/
    │   └── repos/             # tarred git repos with known stack states
    └── e2e/
```

The **`shared/` crate** is important: it defines the IPC types once,
imported by both `daemon/` and `gui/src-tauri/`. TS types are generated
from `shared/` via `ts-rs`. Single source of truth.

---

## 8. Concrete version pins (initial)

| Component         | Version  | Notes |
|-------------------|----------|-------|
| Rust              | 1.80+    | Edition 2021 |
| Tauri             | 2.0      | Latest stable at start |
| jsonrpsee         | 0.24+    | |
| octocrab          | 0.41+    | |
| gitoxide (`gix`)  | latest   | Tentative; may swap to `git2` |
| sqlx              | 0.8+     | Or rusqlite if migrations annoy |
| notify            | 6.x      | |
| Node / pnpm       | 20.x / 9 | |
| React             | 19.x     | Latest stable |
| Vite              | 5.x+     | Default from Tauri |
| TypeScript        | 5.5+     | |
| Monaco editor     | 0.50+    | |
| Tailwind          | 3.4+     | |
| Zustand           | 4.5+     | |
| shadcn CLI        | latest   | `pnpm dlx shadcn@latest` |
| `gh` CLI          | 2.50+    | We rely on `gh pr edit --base` etc |
| `git-spice`       | (pin)    | Confirm minimum at M0    |

---

## 9. Things we explicitly are NOT using

- **Electron** — see §1.
- **Redux** — Zustand is sufficient.
- **TanStack Query** — our data is push-based.
- **Material UI / Chakra / Ant Design** — too opinionated; shadcn + Tailwind wins.
- **A pre-bundled component library (Radix directly)** — shadcn already
  wraps Radix and gives us ownership of the component source.
- **gRPC / Protobuf** — JSON-RPC is right-sized.
- **Webpack / Turbopack** — Vite.
- **A separate Node.js process at runtime** — the daemon is Rust; Node is
  only present at build time for Vite.
- **OAuth callback server** — Device Flow only when we add native auth.

---

## 10. Decisions to confirm during M0 (Week 0)

| Item | Default | Confirm by |
|------|---------|------------|
| 3-way merge editor: Monaco vs CodeMirror | Try Monaco first | Day 4 |
| `gix` vs `git2` for local git reads | `gix` | Day 2 |
| `sqlx` vs `rusqlite` for journal | `sqlx` | M1 start |
| ts-rs vs specta for type generation | ts-rs (simpler) | Day 1 |
| Tauri IPC vs raw socket for daemon connection from Tauri Rust side | Raw `tokio::net::UnixStream` in Tauri's Rust process | Day 1 |
