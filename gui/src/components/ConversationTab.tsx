/**
 * ConversationTab — review-thread list + comment / review forms.
 *
 * Pipeline restyle: section labels in mono micro-caps; thread cards
 * with bubble layout (avatar circle + author + timestamp + body);
 * forms in plain card surfaces. Action verbs (Approve / Request
 * changes / Comment) use the existing destructive variant only for
 * "request changes" — Approve is the brand primary, Comment is
 * outline.
 *
 * Behaviour unchanged from M4; this is purely visual.
 */

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import type { ReviewComment, ReviewEvent, ReviewThread } from "@/ipc";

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

export function ConversationTab({
  owner,
  repo,
  prNumber,
}: ConversationTabProps) {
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
          // No bundled comments from this entry point — drafts come
          // through the pending-review buffer in Phase C. Pass an
          // empty array so the daemon's strict params still validate.
          comments: [],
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
    <div className="mx-auto flex max-w-3xl flex-col gap-6">
      <section className="flex flex-col gap-3">
        <SectionLabel>Threads · {threads.length}</SectionLabel>
        {threads.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">No threads yet.</p>
        ) : (
          threads.map((t) => <ThreadCard key={t.id} thread={t} />)
        )}
      </section>

      <section className="flex flex-col gap-2.5 rounded-lg border border-border bg-card p-4">
        <SectionLabel>Add a comment</SectionLabel>
        <div className="flex items-center gap-2">
          <Input
            placeholder="file path"
            value={draft.file_path}
            onChange={(e) => setDraft({ ...draft, file_path: e.target.value })}
            className="flex-1 font-mono text-[12px]"
          />
          <Input
            type="number"
            min={1}
            value={draft.line}
            onChange={(e) =>
              setDraft({
                ...draft,
                line: Math.max(1, Number(e.target.value) || 1),
              })
            }
            className="w-20 font-mono text-[12px]"
          />
        </div>
        <Textarea
          placeholder="Comment body…"
          value={draft.body}
          onChange={(e) => setDraft({ ...draft, body: e.target.value })}
          className="min-h-20"
        />
        <Button size="sm" onClick={postComment} disabled={busy} className="self-start">
          Post comment
        </Button>
      </section>

      <section className="flex flex-col gap-2.5 rounded-lg border border-border bg-card p-4">
        <SectionLabel>Submit a review</SectionLabel>
        <Textarea
          placeholder="Summary (optional)…"
          value={reviewBody}
          onChange={(e) => setReviewBody(e.target.value)}
          className="min-h-20"
        />
        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => submit("APPROVE")} disabled={busy}>
            Approve
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() => submit("COMMENT")}
            disabled={busy}
          >
            Comment
          </Button>
          <Button
            size="sm"
            variant="destructive"
            onClick={() => submit("REQUEST_CHANGES")}
            disabled={busy}
          >
            Request changes
          </Button>
        </div>
      </section>

      {status && (
        <p className="text-[11px] text-muted-foreground">{status}</p>
      )}
    </div>
  );
}

/* ─── building blocks ───────────────────────────────────── */

function SectionLabel({ children }: { children: React.ReactNode }) {
  return (
    <h3 className="font-mono text-[11px] tracking-[0.04em] text-ink-faint uppercase">
      {children}
    </h3>
  );
}

function ThreadCard({ thread }: { thread: ReviewThread }) {
  return (
    <article className="rounded-lg border border-border bg-card p-4">
      <header className="flex items-center gap-2 text-[11px] text-muted-foreground">
        <code className="font-mono">
          on {thread.file_path}:{thread.line}
        </code>
        {thread.is_resolved && (
          <span className="rounded bg-success/10 px-1.5 py-0.5 text-[10px] font-medium text-success">
            resolved
          </span>
        )}
        {thread.is_outdated && (
          <span className="rounded border border-border-soft px-1.5 py-0.5 text-[10px] font-medium text-ink-faint">
            outdated
          </span>
        )}
      </header>
      <ul className="mt-3 flex flex-col gap-3">
        {thread.comments.map((c, i) => (
          <li
            key={c.id}
            className={
              i > 0
                ? "border-t border-border-soft pt-3"
                : ""
            }
          >
            <Bubble comment={c} />
          </li>
        ))}
      </ul>
    </article>
  );
}

function Bubble({ comment }: { comment: ReviewComment }) {
  const initial = comment.author.slice(0, 1).toLowerCase();
  return (
    <div className="flex gap-3">
      <div className="flex size-7 shrink-0 items-center justify-center rounded-full bg-primary text-[12px] font-semibold text-primary-foreground">
        {initial}
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className="text-[13px] font-semibold text-foreground">
            {comment.author}
          </span>
          <span className="text-[11px] text-ink-faint">
            {comment.created_at}
          </span>
        </div>
        <p className="mt-1 text-[13.5px] leading-relaxed whitespace-pre-wrap text-foreground">
          {comment.body}
        </p>
      </div>
    </div>
  );
}
