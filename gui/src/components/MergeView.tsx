/**
 * MergeView — thin React wrapper around CodeMirror's MergeView.
 *
 * Three-way conflict resolution lives at a higher level: this
 * component shows BASE in a read-only header pane (collapsible) and
 * OURS vs THEIRS in CodeMirror's two-way merge view below. The user
 * edits in the OURS pane; "Use theirs" replaces OURS with THEIRS
 * (with editor diff highlighting); "Save resolution" hands the OURS
 * buffer back to the parent.
 *
 * That layout matches git's stage 1/2/3 conflict files exactly — we
 * just don't put BASE inside the merge view itself because @codemirror/
 * merge is two-pane.
 */

import { useCallback, useEffect, useRef, useState } from "react";

import { MergeView as CmMergeView } from "@codemirror/merge";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

import { Button } from "@/components/ui/button";

export interface ThreeWaySources {
  base: string;
  ours: string;
  theirs: string;
}

export interface MergeViewProps {
  sources: ThreeWaySources;
  /**
   * Called when the user clicks "Save resolution". Receives the
   * current OURS pane content. The parent decides what to do
   * (write to disk, mark conflict resolved, ...).
   */
  onSave: (resolved: string) => void | Promise<void>;
}

export function MergeView({ sources, onSave }: MergeViewProps) {
  const mergeMountRef = useRef<HTMLDivElement | null>(null);
  const baseMountRef = useRef<HTMLDivElement | null>(null);
  const mergeRef = useRef<CmMergeView | null>(null);
  const baseEditorRef = useRef<EditorView | null>(null);
  const [showBase, setShowBase] = useState(true);
  const [saving, setSaving] = useState(false);

  // Build the two-pane CodeMirror MergeView once per `sources` value
  // identity. Identity reset = the parent loaded a new conflict.
  useEffect(() => {
    if (!mergeMountRef.current) return;
    // Tear down any prior view first.
    mergeRef.current?.destroy();
    mergeRef.current = new CmMergeView({
      a: { doc: sources.ours, extensions: [EditorView.lineWrapping] },
      b: { doc: sources.theirs, extensions: [EditorView.lineWrapping, EditorState.readOnly.of(true)] },
      parent: mergeMountRef.current,
      orientation: "a-b",
      revertControls: "b-to-a",
      highlightChanges: true,
      collapseUnchanged: { margin: 3, minSize: 4 },
    });
    return () => {
      mergeRef.current?.destroy();
      mergeRef.current = null;
    };
  }, [sources]);

  // Read-only BASE pane above.
  useEffect(() => {
    if (!baseMountRef.current || !showBase) return;
    baseEditorRef.current?.destroy();
    baseEditorRef.current = new EditorView({
      state: EditorState.create({
        doc: sources.base,
        extensions: [
          EditorView.editable.of(false),
          EditorView.lineWrapping,
        ],
      }),
      parent: baseMountRef.current,
    });
    return () => {
      baseEditorRef.current?.destroy();
      baseEditorRef.current = null;
    };
  }, [sources, showBase]);

  const onUseOurs = useCallback(() => {
    const view = mergeRef.current?.a;
    if (!view) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: sources.ours },
    });
  }, [sources]);

  const onUseTheirs = useCallback(() => {
    const view = mergeRef.current?.a;
    if (!view) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: sources.theirs },
    });
  }, [sources]);

  const onSaveClick = useCallback(async () => {
    const view = mergeRef.current?.a;
    if (!view) return;
    setSaving(true);
    try {
      await onSave(view.state.doc.toString());
    } finally {
      setSaving(false);
    }
  }, [onSave]);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <Button size="sm" variant="outline" onClick={onUseOurs}>
          Use ours
        </Button>
        <Button size="sm" variant="outline" onClick={onUseTheirs}>
          Use theirs
        </Button>
        <div className="ml-auto flex items-center gap-2">
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setShowBase((v) => !v)}
          >
            {showBase ? "Hide BASE" : "Show BASE"}
          </Button>
          <Button size="sm" onClick={onSaveClick} disabled={saving}>
            {saving ? "Saving…" : "Save resolution"}
          </Button>
        </div>
      </div>

      {showBase && (
        <div className="flex flex-col gap-1">
          <p className="text-xs font-medium text-muted-foreground">BASE (common ancestor, read-only)</p>
          <div
            ref={baseMountRef}
            className="cm-mount-base overflow-auto rounded-md border border-border bg-muted/30 font-mono text-sm"
          />
        </div>
      )}

      <div className="flex flex-col gap-1">
        <p className="text-xs font-medium text-muted-foreground">
          OURS (editable, left) · THEIRS (read-only, right)
        </p>
        <div
          ref={mergeMountRef}
          className="cm-mount-merge overflow-auto rounded-md border border-border font-mono text-sm"
        />
      </div>
    </div>
  );
}
