/**
 * RateLimitChip — compact display of the daemon's last rate-limit
 * snapshot, anchored in the TopBar.
 *
 * Shows the bucket with the **lowest remaining fraction** (because
 * that's the one that'll bite first) plus a tooltip listing every
 * bucket the daemon forwarded from GitHub. Colors:
 *
 *   ≥ 25% remaining  → neutral (muted)
 *   10–25% remaining → amber  (warning)
 *   <  10% remaining → red    (critical, pulses)
 *
 * The pulsing-red state replaces the toast we considered: it's
 * always visible at the top of the window, so the user notices
 * without a transient interruption. If a toast lib lands later,
 * mirror this threshold as a one-shot "low-quota" event.
 *
 * Hidden when there's no data yet (daemon hasn't polled / mock
 * mode disabled) — chip with "—/—" reads worse than a gap.
 */

import { useEffect, useState } from "react";

import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import type { RateLimitReport } from "@/ipc/generated/RateLimitReport";
import type { RateLimitSnapshot } from "@/ipc/generated/RateLimitSnapshot";

interface RateLimitChipProps {
  report: RateLimitReport | null;
}

type Severity = "ok" | "warn" | "critical";

export function RateLimitChip({ report }: RateLimitChipProps) {
  // Re-render once a minute so "resets in" stays current without
  // pushing a new event each second. Cheap — pure state bump.
  const [, setTick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setTick((n) => n + 1), 30_000);
    return () => clearInterval(t);
  }, []);

  if (!report || report.snapshots.length === 0) return null;

  const worst = pickWorst(report.snapshots);
  if (!worst) return null;

  const severity = severityFor(worst);
  const colorClass = severityClass(severity);

  return (
    <TooltipProvider delayDuration={150}>
      <Tooltip>
        <TooltipTrigger asChild>
          <button
            type="button"
            aria-label={`GitHub rate limit: ${worst.resource} ${worst.remaining}/${worst.limit}`}
            className={
              "inline-flex h-7 items-center gap-1.5 rounded-md border px-2 font-mono text-[11px] " +
              "transition-colors " +
              colorClass +
              (severity === "critical" ? " animate-pulse" : "")
            }
          >
            <span className="opacity-70">{worst.resource}</span>
            <span className="tabular-nums">
              {worst.remaining.toLocaleString()}
            </span>
          </button>
        </TooltipTrigger>
        <TooltipContent
          side="bottom"
          className="bg-popover text-popover-foreground"
        >
          <div className="flex flex-col gap-2 px-1 py-1 text-[11px]">
            <div className="font-semibold text-foreground">
              GitHub API rate limits
            </div>
            <table className="border-separate border-spacing-x-3 border-spacing-y-0.5">
              <tbody>
                {[...report.snapshots]
                  .filter((s) => s.limit > 0)
                  .sort(
                    (a, b) =>
                      remainingFraction(a) - remainingFraction(b),
                  )
                  .map((s) => (
                    <tr key={s.resource}>
                      <td className="text-muted-foreground">{s.resource}</td>
                      <td className="text-right tabular-nums text-foreground">
                        {s.remaining.toLocaleString()} /{" "}
                        {s.limit.toLocaleString()}
                      </td>
                      <td className="text-right text-muted-foreground">
                        resets {formatResetIn(Number(s.reset_at_unix))}
                      </td>
                    </tr>
                  ))}
              </tbody>
            </table>
            <div className="text-[10px] text-muted-foreground">
              fetched {formatRelative(Number(report.fetched_at_unix))}
            </div>
          </div>
        </TooltipContent>
      </Tooltip>
    </TooltipProvider>
  );
}

/* ─── helpers ───────────────────────────────────── */

function pickWorst(snapshots: RateLimitSnapshot[]): RateLimitSnapshot | null {
  const withLimit = snapshots.filter((s) => s.limit > 0);
  if (withLimit.length === 0) return null;
  return withLimit.reduce((acc, s) =>
    remainingFraction(s) < remainingFraction(acc) ? s : acc,
  );
}

function remainingFraction(s: RateLimitSnapshot): number {
  if (s.limit === 0) return 1;
  return s.remaining / s.limit;
}

function severityFor(s: RateLimitSnapshot): Severity {
  const frac = remainingFraction(s);
  if (frac < 0.1) return "critical";
  if (frac < 0.25) return "warn";
  return "ok";
}

function severityClass(sev: Severity): string {
  // Pure tailwind classes; matches the existing design tokens used
  // elsewhere (border-border-soft, bg-card, etc.) so the chip blends
  // with TopBar at the "ok" level.
  switch (sev) {
    case "critical":
      return "border-destructive bg-destructive/10 text-destructive";
    case "warn":
      // No `warning` token in the design system; reach for amber-ish
      // tailwind defaults that read on both light and dark themes.
      return "border-amber-500/40 bg-amber-500/10 text-amber-600 dark:text-amber-400";
    case "ok":
    default:
      return "border-border-soft bg-card text-muted-foreground hover:text-foreground";
  }
}

function formatResetIn(resetAtUnix: number): string {
  const now = Math.floor(Date.now() / 1000);
  const sec = resetAtUnix - now;
  if (sec <= 0) return "now";
  if (sec < 60) return `in ${sec}s`;
  const min = Math.round(sec / 60);
  if (min < 60) return `in ${min}m`;
  return `in ${Math.round(min / 60)}h`;
}

function formatRelative(unix: number): string {
  const dSec = Math.max(0, Math.round(Date.now() / 1000 - unix));
  if (dSec < 5) return "just now";
  if (dSec < 60) return `${dSec}s ago`;
  const dMin = Math.round(dSec / 60);
  if (dMin < 60) return `${dMin}m ago`;
  return `${Math.round(dMin / 60)}h ago`;
}
