/**
 * InlineComposer — small DOM widget that anchors a comment textarea
 * to a specific line in the Monaco DiffEditor.
 *
 * Rendered into Monaco via `addContentWidget` (in DiffViewer) — the
 * widget host is responsible for mounting/unmounting; this component
 * just owns the body state + Save/Cancel/Delete actions.
 *
 * Editing an existing draft pre-fills the body and shows a Delete
 * button; new drafts only show Save / Cancel.
 */

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";

interface InlineComposerProps {
  /** File path under review — read-only, just for the label. */
  path: string;
  /** 1-based line in the file. */
  line: number;
  /** "LEFT" or "RIGHT". */
  side: string;
  /** Existing body, when editing a prior draft. */
  initialBody?: string;
  /** Called with the trimmed body on Save. Empty body submits aren't allowed. */
  onSave: (body: string) => void;
  /** Cancel closes the widget without writing anything. */
  onCancel: () => void;
  /** When set, a Delete button is shown — used in edit mode. */
  onDelete?: () => void;
}

export function InlineComposer({
  path,
  line,
  side,
  initialBody = "",
  onSave,
  onCancel,
  onDelete,
}: InlineComposerProps) {
  const [body, setBody] = useState(initialBody);
  const taRef = useRef<HTMLTextAreaElement | null>(null);

  // Autofocus the textarea so the user can start typing immediately.
  useEffect(() => {
    taRef.current?.focus();
    // Move caret to end of any pre-filled body.
    if (initialBody && taRef.current) {
      taRef.current.setSelectionRange(initialBody.length, initialBody.length);
    }
  }, [initialBody]);

  const trimmed = body.trim();
  const canSave = trimmed.length > 0;

  // Submit on ⌘/Ctrl+Enter, cancel on Escape — matches GitHub's own
  // composer hotkeys.
  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && canSave) {
      e.preventDefault();
      onSave(trimmed);
    } else if (e.key === "Escape") {
      e.preventDefault();
      onCancel();
    }
  };

  return (
    <div
      className="rounded-lg border border-border bg-card p-3 shadow-lg"
      style={{ width: 420 }}
      // Prevent Monaco from stealing focus / handling our key events.
      onClick={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
    >
      <div className="mb-2 flex items-center justify-between font-mono text-[11px] text-muted-foreground">
        <span className="truncate">
          {path}:{line}
        </span>
        <span className="text-[10px] uppercase tracking-[0.04em] text-ink-faint">
          {side === "LEFT" ? "base" : "head"}
        </span>
      </div>
      <Textarea
        ref={taRef}
        placeholder="Leave a comment…"
        value={body}
        onChange={(e) => setBody(e.target.value)}
        onKeyDown={onKeyDown}
        className="min-h-24 text-[13px]"
      />
      <div className="mt-2 flex items-center justify-between gap-2">
        <div className="text-[10px] text-ink-faint">⌘↵ to save · esc to cancel</div>
        <div className="flex gap-2">
          {onDelete && (
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={onDelete}
              className="text-destructive"
            >
              Delete
            </Button>
          )}
          <Button type="button" size="sm" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={!canSave}
            onClick={() => onSave(trimmed)}
          >
            Save draft
          </Button>
        </div>
      </div>
    </div>
  );
}
