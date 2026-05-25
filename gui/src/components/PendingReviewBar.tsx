/**
 * PendingReviewBar — sticky footer that appears whenever the user
 * has at least one draft in the pending-review buffer.
 *
 * Click "Review changes" → opens SubmitReviewDialog. Submitting from
 * the dialog clears the buffer; canceling leaves drafts in place.
 *
 * The bar lives inside PrDetail's body so it doesn't span the full
 * window (the sidebar shouldn't be covered).
 */

import { useState } from "react";

import { Button } from "@/components/ui/button";
import { SubmitReviewDialog } from "@/components/SubmitReviewDialog";
import type { DraftComment } from "@/ipc";

interface PendingReviewBarProps {
  owner: string;
  repo: string;
  prNumber: number;
  drafts: DraftComment[];
  /** Called after a successful submit so the buffer clears. */
  onSubmitted: () => void;
  /** Discards every draft without submitting. Confirmed inline. */
  onDiscardAll: () => void;
}

export function PendingReviewBar({
  owner,
  repo,
  prNumber,
  drafts,
  onSubmitted,
  onDiscardAll,
}: PendingReviewBarProps) {
  const [open, setOpen] = useState(false);
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);

  if (drafts.length === 0) return null;

  const reachable = Boolean(owner && repo);

  return (
    <>
      <div className="sticky bottom-0 z-20 border-t border-border bg-card/95 px-7 py-3 shadow-[0_-4px_12px_rgba(0,0,0,0.04)] backdrop-blur">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <span className="font-serif text-[18px] italic text-foreground">
              {drafts.length} pending {drafts.length === 1 ? "comment" : "comments"}
            </span>
            <span className="font-mono text-[11px] text-muted-foreground">
              drafts saved locally · submit to post on GitHub
            </span>
          </div>
          <div className="flex items-center gap-2">
            {confirmingDiscard ? (
              <>
                <span className="font-mono text-[11px] text-muted-foreground">
                  discard all drafts?
                </span>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  onClick={() => setConfirmingDiscard(false)}
                >
                  Keep
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="destructive"
                  onClick={() => {
                    onDiscardAll();
                    setConfirmingDiscard(false);
                  }}
                >
                  Discard
                </Button>
              </>
            ) : (
              <>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  onClick={() => setConfirmingDiscard(true)}
                  className="text-muted-foreground"
                >
                  Discard all
                </Button>
                <Button
                  type="button"
                  size="sm"
                  onClick={() => setOpen(true)}
                  disabled={!reachable}
                  title={
                    reachable
                      ? "Submit drafts as one review on GitHub"
                      : "Real GitHub submission needs a non-mock PR"
                  }
                >
                  Review changes
                </Button>
              </>
            )}
          </div>
        </div>
      </div>
      <SubmitReviewDialog
        open={open}
        onOpenChange={setOpen}
        owner={owner}
        repo={repo}
        prNumber={prNumber}
        drafts={drafts}
        onSubmitted={() => {
          setOpen(false);
          onSubmitted();
        }}
      />
    </>
  );
}
