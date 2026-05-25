/**
 * OnboardingScreen / Empty state — Pipeline redesign.
 *
 * Centered, sparse, editorial. Matches the design's EmptyState
 * (italic-serif headline + muted paragraph + two buttons) but keeps
 * the prerequisite checks + the path input that v1.0 still relies on
 * because we don't have OS file pickers wired here.
 *
 * Doubles as both:
 *   - first-launch screen (when reposList returns 0)
 *   - "Empty state" sidebar entry (always reachable)
 *
 * The path-input field stays — Tauri's dialog plugin isn't wired in
 * for native folder pickers yet (defer to v1.1); pasting an absolute
 * path is the working path for now.
 */

import { useCallback, useEffect, useState } from "react";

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
  const { ping, status } = useDaemon();
  const [checks, setChecks] = useState<CheckRow[]>(INITIAL_CHECKS);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);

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
    <div className="flex h-full items-center justify-center px-8 py-10">
      <div className="flex w-full max-w-md flex-col items-center text-center">
        <PipelineGlyph />

        <h2 className="mt-6 font-serif text-[38px] italic leading-tight tracking-[-0.8px] text-foreground">
          No repository yet.
        </h2>
        <p className="mt-2.5 max-w-sm text-[14px] leading-relaxed text-muted-foreground">
          Point Stackd at a folder managed with git-spice. We'll surface
          the whole stack, with PRs, diffs, and conflicts in one view.
        </p>

        <div className="mt-6 flex w-full max-w-sm flex-col gap-3">
          <div className="flex gap-2">
            <Input
              value={path}
              onChange={(e) => setPath(e.target.value)}
              placeholder="/absolute/path/to/repo"
              spellCheck={false}
              className="h-10 font-mono text-[12px]"
            />
            <PipelineButton
              density="empty"
              onClick={submit}
              disabled={busy || !path.trim()}
            >
              Open
            </PipelineButton>
          </div>
          <Button variant="ghost" size="sm" onClick={onDismiss}>
            Skip — I'll add a repo later
          </Button>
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
