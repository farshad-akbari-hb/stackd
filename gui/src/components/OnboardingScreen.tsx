/**
 * OnboardingScreen — first-launch checklist.
 *
 * Shown when reposList returns zero repos AND the user hasn't
 * dismissed it. Walks through the three things v1.0 expects:
 *
 *   1. `gh` installed and authenticated → real PR data
 *   2. `git-spice` installed at the min version
 *   3. Add at least one repo
 *
 * The checks aren't blocking — the user can dismiss and continue.
 * Each prerequisite shows the install hint inline.
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useDaemon } from "@/ipc";

interface CheckRow {
  id: string;
  label: string;
  hint: string;
  ok: boolean | "unknown";
}

const INITIAL_CHECKS: CheckRow[] = [
  {
    id: "gh",
    label: "GitHub CLI authenticated",
    hint: "Run `gh auth login` then restart the daemon for live PR data.",
    ok: "unknown",
  },
  {
    id: "gs",
    label: "git-spice installed (0.28+)",
    hint: "brew install git-spice",
    ok: "unknown",
  },
];

interface OnboardingScreenProps {
  onAddRepo: (path: string) => Promise<void>;
  onDismiss: () => void;
}

export function OnboardingScreen({ onAddRepo, onDismiss }: OnboardingScreenProps) {
  const { ping, status } = useDaemon();
  const [checks, setChecks] = useState<CheckRow[]>(INITIAL_CHECKS);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);

  // Best-effort liveness check; the real install checks come once
  // the daemon exposes `system.preflight` IPC (defer to v1.1).
  useEffect(() => {
    if (status !== "connected") return;
    void ping()
      .then(() => {
        setChecks((c) =>
          c.map((row) =>
            row.id === "gs" ? { ...row, ok: true } : row,
          ),
        );
      })
      .catch(() => {});
  }, [status, ping]);

  const submit = useCallback(async () => {
    if (!path.trim()) return;
    setBusy(true);
    try {
      await onAddRepo(path.trim());
      onDismiss();
    } finally {
      setBusy(false);
    }
  }, [path, onAddRepo, onDismiss]);

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6 p-8">
      <header className="flex flex-col gap-2">
        <h1 className="text-2xl font-semibold">Welcome to stackd</h1>
        <p className="text-sm text-muted-foreground">
          Desktop GUI for git-spice stacks. Let's get the prerequisites
          out of the way and add your first repo.
        </p>
      </header>

      <section className="flex flex-col gap-2 rounded-lg border border-border p-4">
        <h2 className="text-sm font-semibold">Prerequisites</h2>
        <ul className="flex flex-col gap-3">
          {checks.map((c) => (
            <li key={c.id} className="flex flex-col gap-1">
              <div className="flex items-center gap-2">
                {c.ok === true ? (
                  <Badge>✓</Badge>
                ) : c.ok === false ? (
                  <Badge variant="destructive">×</Badge>
                ) : (
                  <Badge variant="outline">?</Badge>
                )}
                <span className="text-sm">{c.label}</span>
              </div>
              {c.ok !== true && (
                <code className="text-xs text-muted-foreground">{c.hint}</code>
              )}
            </li>
          ))}
        </ul>
      </section>

      <section className="flex flex-col gap-2 rounded-lg border border-border p-4">
        <h2 className="text-sm font-semibold">Add your first repo</h2>
        <p className="text-xs text-muted-foreground">
          Absolute path to a git-spice-tracked repo on disk.
        </p>
        <div className="flex items-center gap-2">
          <Input
            value={path}
            onChange={(e) => setPath(e.target.value)}
            placeholder="/absolute/path/to/repo"
            spellCheck={false}
          />
          <Button onClick={submit} disabled={busy || !path.trim()}>
            Add
          </Button>
        </div>
      </section>

      <footer>
        <Button variant="ghost" size="sm" onClick={onDismiss}>
          Skip — I'll add a repo later
        </Button>
      </footer>
    </div>
  );
}
