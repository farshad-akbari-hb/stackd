/**
 * OnboardingScreen / Add repository — Pipeline redesign.
 *
 * Doubles as:
 *   - first-launch screen (when reposList returns 0)
 *   - the "Add repository" sidebar entry (always reachable)
 *
 * Two ways to add a repo:
 *   1. Native folder picker via tauri-plugin-dialog. Selecting a
 *      folder populates the input AND fires onAddRepo immediately —
 *      one click typical case.
 *   2. Type / paste a path manually and click Open. Useful for
 *      keyboard users and remote paths where the picker is awkward.
 *
 * The headline + Skip button adjust to context:
 *   - 0 repos → "No repository yet." / Skip button visible
 *   - 1+ repos → "Open another repository." / Skip hidden
 */

import { useCallback, useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

import { Button } from "@/components/ui/button";
import { PipelineButton } from "@/components/PipelineButton";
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

export function OnboardingScreen({
  onAddRepo,
  onDismiss,
}: OnboardingScreenProps) {
  const { ping, status, reposList } = useDaemon();
  const [checks, setChecks] = useState<CheckRow[]>(INITIAL_CHECKS);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [repoCount, setRepoCount] = useState<number | null>(null);

  // Best-effort liveness check; the real install checks come once
  // the daemon exposes `system.preflight` IPC (defer to v1.1).
  useEffect(() => {
    if (status !== "connected") return;
    void ping()
      .then(() => {
        setChecks((c) =>
          c.map((row) => (row.id === "gs" ? { ...row, ok: true } : row)),
        );
      })
      .catch(() => {});
  }, [status, ping]);

  // Live repo count so the headline + Skip button match context.
  useEffect(() => {
    if (status !== "connected") return;
    void reposList()
      .then((list) => setRepoCount(list.repos.length))
      .catch(() => {});
  }, [status, reposList]);

  const submit = useCallback(
    async (p: string) => {
      const trimmed = p.trim();
      if (!trimmed) return;
      setBusy(true);
      setError(null);
      try {
        await onAddRepo(trimmed);
        setPath("");
        onDismiss();
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [onAddRepo, onDismiss],
  );

  /** Native folder picker. Tauri returns `string | null`. */
  const choose = useCallback(async () => {
    setError(null);
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: "Choose a git-spice tracked repo",
      });
      if (typeof picked === "string" && picked.length > 0) {
        setPath(picked);
        await submit(picked);
      }
    } catch (e) {
      setError(`Folder picker failed: ${e}`);
    }
  }, [submit]);

  const headline =
    repoCount && repoCount > 0
      ? "Open another repository."
      : "No repository yet.";
  const showSkip = !repoCount;

  return (
    <div className="flex h-full items-center justify-center px-8 py-10">
      <div className="flex w-full max-w-md flex-col items-center text-center">
        <PipelineGlyph />

        <h2 className="mt-6 font-serif text-[38px] italic leading-tight tracking-[-0.8px] text-foreground">
          {headline}
        </h2>
        <p className="mt-2.5 max-w-sm text-[14px] leading-relaxed text-muted-foreground">
          Point Stackd at a folder managed with git-spice. We'll surface
          the whole stack, with PRs, diffs, and conflicts in one view.
        </p>

        <div className="mt-6 flex w-full max-w-sm flex-col gap-3">
          <PipelineButton density="empty" onClick={choose} disabled={busy}>
            Choose folder…
          </PipelineButton>
          <div className="flex items-center gap-2">
            <div className="h-px flex-1 bg-border-soft" />
            <span className="font-mono text-[10px] uppercase tracking-[0.04em] text-ink-faint">
              or paste a path
            </span>
            <div className="h-px flex-1 bg-border-soft" />
          </div>
          <div className="flex gap-2">
            <Input
              value={path}
              onChange={(e) => setPath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void submit(path);
              }}
              placeholder="/absolute/path/to/repo"
              spellCheck={false}
              className="h-10 font-mono text-[12px]"
              disabled={busy}
            />
            <PipelineButton
              density="empty"
              variant="outline"
              onClick={() => void submit(path)}
              disabled={busy || !path.trim()}
            >
              Open
            </PipelineButton>
          </div>
          {error && (
            <p className="text-[12px] text-destructive">{error}</p>
          )}
          {showSkip && (
            <Button variant="ghost" size="sm" onClick={onDismiss}>
              Skip — I'll add a repo later
            </Button>
          )}
        </div>

        {/* Prereq checks — compact, monospaced */}
        <section className="mt-8 w-full max-w-sm rounded-lg border border-border-soft bg-card px-4 py-3.5 text-left">
          <h3 className="font-mono text-[10px] tracking-[0.06em] text-ink-faint uppercase">
            Prerequisites
          </h3>
          <ul className="mt-2 flex flex-col gap-2.5">
            {checks.map((c) => (
              <li key={c.id} className="flex flex-col gap-1">
                <div className="flex items-center gap-2 text-[13px]">
                  <StatusDot ok={c.ok} />
                  <span className="text-foreground">{c.label}</span>
                </div>
                {c.ok !== true && (
                  <code className="ml-5 font-mono text-[11px] text-muted-foreground">
                    {c.hint}
                  </code>
                )}
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  );
}

function StatusDot({ ok }: { ok: boolean | "unknown" }) {
  const cls =
    ok === true ? "bg-success" : ok === false ? "bg-destructive" : "bg-ink-faint";
  return <span className={"inline-block size-2 rounded-full " + cls} />;
}

/** Three-stop "pipeline" glyph from the design source — same shape
 *  as PipeLogo but bigger, with dashed connectors so it reads as
 *  "stack of nothing yet". */
function PipelineGlyph() {
  return (
    <svg
      width="56"
      height="20"
      viewBox="0 0 56 20"
      fill="none"
      className="text-muted-foreground"
      aria-hidden="true"
    >
      <circle cx="6" cy="10" r="4.5" stroke="currentColor" strokeWidth="1.4" />
      <line
        x1="11"
        y1="10"
        x2="22"
        y2="10"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeDasharray="2 2"
        className="text-border"
      />
      <circle cx="28" cy="10" r="4.5" stroke="currentColor" strokeWidth="1.4" />
      <line
        x1="33"
        y1="10"
        x2="44"
        y2="10"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeDasharray="2 2"
        className="text-border"
      />
      <circle cx="50" cy="10" r="4.5" className="fill-primary stroke-none" />
    </svg>
  );
}
