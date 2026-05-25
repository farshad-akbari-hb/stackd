/**
 * useRateLimit — current GitHub rate-limit snapshot from the daemon.
 *
 * The daemon polls `GET /rate_limit` every 60s and publishes the
 * report on the `rate_limit.updated` channel. This hook subscribes
 * (via the parent App's daemon connection, which already owns the
 * single Tauri `daemon://event` listener) and exposes the latest
 * report so the RateLimitChip can render.
 *
 * Subscription itself happens in App.tsx alongside the other
 * `stack.updated` / `prs.updated` subscriptions, since the daemon's
 * subscribe API is connection-scoped. This hook is read-only — it
 * receives events that App.tsx forwards via `onRateLimitEvent`.
 *
 * No persistence — on daemon restart the chip simply renders blank
 * until the next poll lands (≤60s).
 */

import { useCallback, useState } from "react";

import type { RateLimitReport } from "@/ipc/generated/RateLimitReport";

export interface UseRateLimitResult {
  report: RateLimitReport | null;
  /** Pass to the App-level daemon `onEvent` handler so it routes
   *  `rate_limit.updated` payloads here without each hook subscribing
   *  to the Tauri listener itself. */
  ingest: (data: unknown) => void;
}

export function useRateLimit(): UseRateLimitResult {
  const [report, setReport] = useState<RateLimitReport | null>(null);

  const ingest = useCallback((data: unknown) => {
    // The daemon serializes RateLimitReport directly into the event
    // `data` field; trust the shape (it's ts-rs generated). We still
    // null-guard so a malformed payload (e.g. mid-version mismatch)
    // doesn't crash the UI.
    if (!data || typeof data !== "object") return;
    const r = data as RateLimitReport;
    if (!Array.isArray(r.snapshots)) return;
    setReport(r);
  }, []);

  return { report, ingest };
}
