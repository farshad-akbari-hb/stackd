# stackd

> Desktop GUI for the [git-spice](https://github.com/abhinav/git-spice)
> stacked-PR workflow. Tauri 2 + React 19 frontend + Rust daemon.

**Status:** pre-alpha. M0 (Foundation) complete; M1 next. See
[M0-RESULTS.md](M0-RESULTS.md) for current capabilities and
[IMPLEMENTATION-PLAN.md](IMPLEMENTATION-PLAN.md) for the full
roadmap.

## What works today

- Tauri 2 desktop shell with a live daemon connection that
  auto-reconnects.
- Browse a git-spice-tracked repo, see its stack tree, watch it
  update within a second of any `gs branch create` / `gs branch
  checkout`.
- Resolve a real `git-spice branch restack` conflict end-to-end
  in-app via CodeMirror's MergeView, including `git add` and
  `gs rebase continue`.
- A "merge bottom PR" orchestrator with mockable adapters; the
  call sequence is covered by automated invariant tests
  (DESIGN.md §12 INV-1, INV-2).

## What doesn't work yet

- No GitHub PR data anywhere — that's M1 Week 2 (`octocrab`
  poller).
- No diff viewer — that's M2.
- No real merge driver against GitHub — that's M3.
- No reviews / inline comments — that's M4.
- Branch ops (`gs branch create` etc.) only via terminal; in-app
  UI for them lands in M5.

## Requirements

- Rust 1.80+ (workspace toolchain).
- Node 20+ and pnpm 10.
- `git-spice` 0.28+ (`brew install git-spice`).
- `gh` 2.50+ — currently unused at runtime; bootstrap in M1 Week 2.
- macOS only for now (Linux + Windows installer pipelines land in
  M6).

## Development

```bash
# One-time
pnpm install
cargo build --workspace

# Daemon (one tab)
STACKD_REPO=/abs/path/to/gs-tracked-repo cargo run -p stackd-daemon

# GUI (another tab)
pnpm dev
```

Or use the root scripts:

```bash
pnpm daemon   # cargo run -p stackd-daemon
pnpm dev      # pnpm -F gui tauri dev
```

The daemon listens on a Unix socket at
`~/Library/Application Support/dev.stackd.stackd/daemon.sock` on
macOS. The GUI auto-connects on launch.

## Layout

```
.
├── daemon/           stackd-daemon Rust binary
│   └── src/
│       ├── ipc/      JSON-RPC-shaped Unix-socket server
│       ├── stack/    git-spice adapter + FS watcher + cached state
│       ├── restack/  conflict read/resolve/continue
│       └── merge/    happy-path orchestrator with mock adapters
├── shared/           Types crate (currently: Stack, Branch)
├── gui/              Tauri 2 + React 19 + Vite + shadcn/ui
│   ├── src-tauri/    Thin Tauri shell + DaemonClient (Rust)
│   └── src/          React app
├── tests/fixtures/   make-fixture-repo.sh + induce-conflict.sh
│                     produce three-branch-stack.tar.gz for tests
└── docs/             Working notes (M0-DECISIONS.md, ADRs later)
```

## Docs

- [DESIGN.md](DESIGN.md) — architecture, invariants, FSM, security model.
- [TECH-STACK.md](TECH-STACK.md) — library picks with reasoning.
- [IMPLEMENTATION-PLAN.md](IMPLEMENTATION-PLAN.md) — week-by-week
  delivery plan, M0 through M6.
- [M0-RESULTS.md](M0-RESULTS.md) — foundation milestone retrospective.
- [docs/M0-DECISIONS.md](docs/M0-DECISIONS.md) — appendable working
  log of decisions.

## License

MIT. (See workspace `Cargo.toml`.)
