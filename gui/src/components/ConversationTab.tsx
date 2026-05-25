/**
 * ConversationTab — review-thread list + submit-review controls.
 *
 * v0.7: list view (one card per thread, chronological replies);
 * comment posting via a `(file, line, body)` form. Inline Monaco
 * widgets that anchor threads next to specific lines in the diff
 * are deferred to v1.0 (D24): the daemon side is complete, but the
 * widget positioning math against Monaco's viewport is fiddly and
 * doesn't ship without a real user to test it against.
 */

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import type { ReviewEvent, ReviewThread } from "@/ipc";

interface ConversationTabProps {
  owner: string;
  repo: string;
  prNumber: number;
}

interface DraftComment {
  file_path: string;
  line: number;
  body: string;
}

const EMPTY_DRAFT: DraftComment = { file_path: "", line: 1, body: "" };

export function ConversationTab({ owner, repo, prNumber }: ConversationTabProps) {
  const [threads, setThreads] = useState<ReviewThread[]>([]);
  const [draft, setDraft] = useState<DraftComment>(EMPTY_DRAFT);
  const [reviewBody, setReviewBody] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const result = await invoke<ReviewThread[]>("pr_review_threads", {
        owner,
        repo,
        prNumber,
      });
      setThreads(result);
    } catch (e) {
      console.error("review_threads", e);
    }
  }, [owner, repo, prNumber]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const postComment = useCallback(async () => {
    if (!draft.body.trim() || !draft.file_path.trim()) return;
    setBusy(true);
    try {
      await invoke("pr_post_comment", {
        owner,
        repo,
        prNumber,
        filePath: draft.file_path,
        line: draft.line,
        body: draft.body,
      });
      setDraft(EMPTY_DRAFT);
      await refresh();
      setStatus("comment posted");
    } catch (e) {
      setStatus(`post failed: ${e}`);
    } finally {
      setBusy(false);
    }
  }, [draft, owner, repo, prNumber, refresh]);

  const submit = useCallback(
    async (event: ReviewEvent) => {
      setBusy(true);
      try {
        await invoke("pr_submit_review", {
          owner,
          repo,
          prNumber,
          event: event.toLowerCase(),
          body: reviewBody || null,
        });
        setReviewBody("");
        setStatus(`review submitted: ${event}`);
        await refresh();
      } catch (e) {
        setStatus(`submit failed: ${e}`);
      } finally {
        setBusy(false);
      }
    },
    [owner, repo, prNumber, reviewBody, refresh],
  );

  return (
    <div className="flex flex-col gap-4">
      <section className="flex flex-col gap-3">
        <h3 className="text-sm font-medium">Threads ({threads.length})</h3>
        {threads.length === 0 ? (
          <p className="text-xs text-muted-foreground">No threads yet.</p>
        ) : (
          threads.map((t) => <ThreadCard key={t.id} thread={t} />)
        )}
      </section>

      <section className="flex flex-col gap-2 rounded-md border border-border p-3">
        <h4 className="text-sm font-medium">Add comment</h4>
        <div className="flex items-center gap-2">
          <Input
            placeholder="file path"
            value={draft.file_path}
            onChange={(e) => setDraft({ ...draft, file_path: e.target.value })}
            className="flex-1"
          />
          <Input
            type="number"
            min={1}
            value={draft.line}
            onChange={(e) =>
              setDraft({ ...draft, line: Math.max(1, Number(e.target.value) || 1) })
            }
            className="w-24"
          />
        </div>
        <Textarea
          placeholder="Comment body…"
          value={draft.body}
          onChange={(e) => setDraft({ ...draft, body: e.target.value })}
        />
        <Button size="sm" onClick={postComment} disabled={busy}>
          Post comment
        </Button>
      </section>

      <section className="flex flex-col gap-2 rounded-md border border-border p-3">
        <h4 className="text-sm font-medium">Submit review</h4>
        <Textarea
          placeholder="Summary (optional)…"
          value={reviewBody}
          onChange={(e) => setReviewBody(e.target.value)}
        />
        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => submit("APPROVE")} disabled={busy}>
            Approve
          </Button>
          <Button
            size="sm"
            variant="destructive"
            onClick={() => submit("REQUEST_CHANGES")}
            disabled={busy}
          >
            Request changes
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() => submit("COMMENT")}
            disabled={busy}
          >
            Comment
          </Button>
        </div>
      </section>

      {status && <p className="text-xs text-muted-foreground">{status}</p>}
    </div>
  );
}

function ThreadCard({ thread }: { thread: ReviewThread }) {
  return (
    <article className="rounded-md border border-border bg-card p-3">
      <header className="flex items-center gap-2">
        <code className="text-xs">{thread.file_path}:{thread.line}</code>
        {thread.is_resolved && <Badge variant="secondary">resolved</Badge>}
        {thread.is_outdated && <Badge variant="outline">outdated</Badge>}
      </header>
      <ul className="mt-2 flex flex-col gap-2">
        {thread.comments.map((c) => (
          <li key={c.id} className="flex flex-col gap-1 rounded border border-border p-2">
            <div className="flex items-center gap-2 text-xs">
              <span className="font-medium">{c.author}</span>
              <span className="text-muted-foreground">{c.created_at}</span>
            </div>
            <p className="whitespace-pre-wrap text-sm">{c.body}</p>
          </li>
        ))}
      </ul>
    </article>
  );
}
