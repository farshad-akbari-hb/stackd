/**
 * SubmitReviewDialog — wraps the pending-review drafts in a verdict
 * + summary and submits them as one atomic POST to GitHub.
 *
 * The drafts arrive pre-baked; this dialog only collects the wrapper
 * (event + body) and routes through `pr_submit_review`. On success
 * the parent clears the buffer; on failure the error stays visible
 * inside the dialog so the user can adjust without losing context.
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
import type { DraftComment, ReviewEvent } from "@/ipc";

interface SubmitReviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  owner: string;
  repo: string;
  prNumber: number;
  drafts: DraftComment[];
  onSubmitted: () => void;
}

export function SubmitReviewDialog({
  open,
  onOpenChange,
  owner,
  repo,
  prNumber,
  drafts,
  onSubmitted,
}: SubmitReviewDialogProps) {
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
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
          comments: drafts,
        });
        setBody("");
        onSubmitted();
      } catch (e) {
        setError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [owner, repo, prNumber, body, drafts, onSubmitted],
  );

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (!busy) onOpenChange(o);
      }}
    >
      <DialogContent className="max-w-[520px]">
        <DialogHeader>
          <DialogTitle className="font-serif text-[24px] italic leading-tight tracking-[-0.5px]">
            Submit review
          </DialogTitle>
          <DialogDescription className="font-mono text-[12px]">
            {owner}/{repo} · PR #{prNumber} · {drafts.length}{" "}
            {drafts.length === 1 ? "comment" : "comments"}
          </DialogDescription>
        </DialogHeader>

        {/* Summary of drafts so the user can sanity-check before posting. */}
        <ul className="max-h-40 space-y-1 overflow-y-auto rounded-md border border-border-soft bg-muted/30 p-2 font-mono text-[11px]">
          {drafts.map((d) => (
            <li
              key={`${d.side}:${d.path}:${d.line}`}
              className="flex gap-2 text-muted-foreground"
            >
              <span className="truncate">
                {d.path}:{d.line}
              </span>
              <span className="ml-auto truncate text-ink-faint">
                {d.body.length > 40 ? d.body.slice(0, 40) + "…" : d.body}
              </span>
            </li>
          ))}
        </ul>

        <div className="flex flex-col gap-2">
          <label className="font-mono text-[11px] tracking-[0.04em] text-ink-faint uppercase">
            Summary (optional)
          </label>
          <Textarea
            placeholder="Overall thoughts on this PR"
            value={body}
            onChange={(e) => setBody(e.target.value)}
            className="min-h-24"
            disabled={busy}
          />
        </div>

        {error && (
          <p className="text-[12px] text-destructive">{error}</p>
        )}

        <DialogFooter className="flex-row justify-between gap-2">
          <DialogClose asChild>
            <Button type="button" variant="ghost" size="sm" disabled={busy}>
              Keep drafting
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
  );
}
