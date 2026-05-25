/**
 * ReviewActionsButton — Approve / Request changes / Comment from the
 * Review screen header, no tab-switch required.
 *
 * Click → opens a small dialog with three verdict pills and an
 * optional summary textarea. Submitting fires `pr_submit_review` with
 * empty `comments` (Phase B is verdict-only; Phase C threads the
 * pending-review buffer in).
 *
 * Self-approval and other GitHub server-side rejections surface as
 * inline error text inside the dialog so the user can adjust without
 * losing their summary.
 */

import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import type { ReviewEvent } from "@/ipc";

interface ReviewActionsButtonProps {
  owner: string;
  repo: string;
  prNumber: number;
  /** Called on successful submit; parent can refresh PR state. */
  onSubmitted?: (event: ReviewEvent) => void;
  /** Disables the trigger — used during page-level loading. */
  disabled?: boolean;
}

export function ReviewActionsButton({
  owner,
  repo,
  prNumber,
  onSubmitted,
  disabled,
}: ReviewActionsButtonProps) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [body, setBody] = useState("");
  const [error, setError] = useState<string | null>(null);

  const submit = useCallback(
    async (event: ReviewEvent) => {
      setBusy(true);
      setError(null);
      try {
        await invoke("pr_submit_review", {
          owner,
          repo,
          prNumber,
          event: event.toLowerCase(),
          body: body.trim() || null,
          // Phase B: verdict-only. Phase C will pass drafts.
          comments: [],
        });
        setBody("");
        setOpen(false);
        onSubmitted?.(event);
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [owner, repo, prNumber, body, onSubmitted],
  );

  // Reachability: when (owner, repo) come back empty from the daemon
  // (pre-Phase-B snapshots, mock fixtures) the API would 404 on the
  // first click. Disable instead of failing silently.
  const reachable = Boolean(owner && repo);

  return (
    <>
      <Button
        type="button"
        size="sm"
        variant="outline"
        onClick={() => setOpen(true)}
        disabled={disabled || !reachable}
        title={
          reachable
            ? "Approve, request changes, or leave a comment on this PR"
            : "Review actions need a GitHub-backed PR (mock fixtures don't expose owner/repo)"
        }
      >
        Review ▾
      </Button>
      <Dialog
        open={open}
        onOpenChange={(o) => {
          if (!busy) setOpen(o);
        }}
      >
        <DialogContent className="max-w-[460px]">
          <DialogHeader>
            <DialogTitle className="font-serif text-[24px] italic leading-tight tracking-[-0.5px]">
              Review PR #{prNumber}
            </DialogTitle>
            <DialogDescription className="font-mono text-[12px]">
              {owner}/{repo}
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-col gap-3">
            <label className="font-mono text-[11px] tracking-[0.04em] text-ink-faint uppercase">
              Summary (optional)
            </label>
            <Textarea
              placeholder="What did you find?"
              value={body}
              onChange={(e) => setBody(e.target.value)}
              className="min-h-24"
              disabled={busy}
            />
            {error && (
              <p className="text-[12px] text-destructive">
                {/* The GitHub API surfaces self-approval as a 422 with
                    a readable message — show it verbatim. */}
                {error}
              </p>
            )}
          </div>

          <DialogFooter className="flex-row justify-between gap-2">
            <DialogClose asChild>
              <Button type="button" variant="ghost" size="sm" disabled={busy}>
                Cancel
              </Button>
            </DialogClose>
            <div className="flex gap-2">
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => submit("COMMENT")}
                disabled={busy}
              >
                Comment
              </Button>
              <Button
                type="button"
                size="sm"
                variant="destructive"
                onClick={() => submit("REQUEST_CHANGES")}
                disabled={busy}
              >
                Request changes
              </Button>
              <Button
                type="button"
                size="sm"
                onClick={() => submit("APPROVE")}
                disabled={busy}
              >
                {busy ? "…" : "Approve"}
              </Button>
            </div>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
