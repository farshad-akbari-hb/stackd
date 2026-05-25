# Troubleshooting

## "Disconnected" banner stays on

The Tauri shell can't reach the daemon. Check:

```bash
ls "$HOME/Library/Application Support/dev.stackd.stackd/daemon.sock"
# macOS — should exist with srw-------

ls "$HOME/.local/share/dev.stackd.stackd/daemon.sock"
# Linux

ps aux | grep stackd-daemon
# Is the daemon actually running?
```

If the socket file exists but the daemon isn't running, delete the
socket file and restart the daemon (the daemon does this itself at
boot, but a previous SIGKILL might've leaked the file).

## No PR data on branches

The daemon's GitHub client is in mock mode by default unless
`gh auth token` returns successfully. Verify:

```bash
gh auth token
```

If that returns a token, restart the daemon. If it doesn't:

```bash
gh auth login
```

Or set `STACKD_GITHUB_TOKEN=ghp_...` before starting the daemon.

## Lock label stuck on a PR

Per DESIGN.md §8, the merge driver adds a `stackd-merging:{user}`
label to the bottom PR when it starts. If the daemon crashed mid-
merge, the label may linger. v1.0 doesn't auto-detect this — drop
to the GitHub UI or `gh` CLI:

```bash
gh pr edit <number> --remove-label "stackd-merging:<user>"
```

Restart the daemon → recovery marks the journal entry failed. The
two-hour stale-label UI (plan §5 W9) lands in v1.1.

## Daemon log file

Daily-rotating at
`~/Library/Application Support/dev.stackd.stackd/logs/daemon.log.<DATE>`
on macOS,
`~/.local/share/dev.stackd.stackd/logs/...` on Linux.

Crank up verbosity with `RUST_LOG=debug` before starting the daemon.
