# Install

stackd is **pre-1.0 pre-distribution**. No signed installer yet.
Build from source.

## Requirements

- Rust 1.80+ (`rustup default stable`)
- Node 20+ and pnpm 10
- `git-spice` 0.28+ (`brew install git-spice`)
- `gh` 2.50+ — optional at v0.1, required from v1.0 onward for real
  PR data

## Build

```bash
git clone https://github.com/farshadakbarin/stackd
cd stackd
pnpm install
cargo build --workspace --release
```

## Run

One command — the daemon auto-spawns alongside Vite via Tauri's
`beforeDevCommand`:

```bash
pnpm -F gui tauri dev
```

You'll see interleaved `[daemon]` and `[vite]` lines in the same
terminal; the daemon dies with the GUI on Ctrl+C. The daemon's
socket lives at
`~/Library/Application Support/dev.stackd.stackd/daemon.sock` on
macOS, `~/.local/share/dev.stackd.stackd/daemon.sock` on Linux.

If you'd rather run the daemon separately (e.g. attached to a
debugger), change `gui/src-tauri/tauri.conf.json` →
`beforeDevCommand` back to `pnpm dev` and start the daemon in a
second terminal: `cargo run -p stackd-daemon`.

For a release build:

```bash
pnpm -F gui tauri build
```

This produces the unsigned bundles under `target/release/bundle/`.

`tauri build` puts the .dmg / .AppImage under
`target/release/bundle/`. Unsigned at v1.0 — see [signing.md](signing.md).

## First-run

1. Click "Add repo" in the sidebar, point at a `git-spice`-tracked
   repo's path.
2. The stack tree appears; click any branch to see its diff.
3. Open the Command Palette with ⌘K (Ctrl+K on Linux).

If the daemon isn't authenticated to GitHub, PR data won't show —
run `gh auth login` and restart the daemon.
