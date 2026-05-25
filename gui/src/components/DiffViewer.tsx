/**
 * DiffViewer — Monaco DiffEditor wrapped in a React component.
 *
 * Uses @monaco-editor/react's <DiffEditor>, which lazily loads
 * Monaco's web workers from a CDN. That's fine for local dev — Tauri
 * permits cross-origin fetches inside webview. For airgapped builds
 * (M6 polish) we'll switch to local-worker bundling via
 * vite-plugin-monaco-editor.
 *
 * Each file is its own Monaco instance. The parent (DiffPane) handles
 * mount/unmount on file switch so models don't pile up — plan §4 W5
 * "Memory cleanup".
 *
 * Inline-review integration (Phase C):
 *   - Hovered line on the RIGHT (modified) side gets a "+ comment"
 *     glyph in the gutter. Click opens an InlineComposer anchored to
 *     that line via Monaco's content-widget API (React portal pattern).
 *   - Existing drafts get a different glyph; clicking them re-opens
 *     the composer in edit mode (pre-filled, with a Delete button).
 *   - Composer save calls onAddDraft; Delete calls onRemoveDraft.
 *     PrDetail owns the pending-review buffer (one per PR).
 *   - LEFT-side (BASE) comments are intentionally deferred — the 90%
 *     case is comments on the new code.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { DiffEditor } from "@monaco-editor/react";
import type * as monaco from "monaco-editor";
import type { DraftComment, FileDiff } from "@/ipc";
import type { DraftKey } from "@/hooks/usePendingReview";
import { useTheme } from "@/hooks/useTheme";
import { InlineComposer } from "@/components/InlineComposer";

interface DiffViewerProps {
  file: FileDiff;
  height?: string | number;
  /** Existing drafts in the active pending-review buffer. Filtered
   *  internally to the ones belonging to this file. */
  drafts?: DraftComment[];
  onAddDraft?: (draft: DraftComment) => void;
  onRemoveDraft?: (key: DraftKey) => void;
}

type Side = "RIGHT"; // LEFT deferred — see header.

interface ComposerState {
  line: number;
  side: Side;
  initialBody: string;
}

export function DiffViewer({
  file,
  height = "60vh",
  drafts = [],
  onAddDraft,
  onRemoveDraft,
}: DiffViewerProps) {
  const { theme } = useTheme();

  // Effective theme follows the user pref + prefers-color-scheme
  // (kept in sync by useTheme; we just translate it for Monaco).
  const monacoTheme =
    theme === "dark"
      ? "vs-dark"
      : theme === "light"
        ? "light"
        : window.matchMedia("(prefers-color-scheme: dark)").matches
          ? "vs-dark"
          : "light";

  // Inline-review enabled only when the parent threads handlers + the
  // file has a usable new_path. Without those we degrade to the
  // pre-Phase-C behavior (plain read-only diff).
  const filePath = file.new_path ?? file.old_path ?? null;
  const reviewable = Boolean(onAddDraft && filePath);

  // ── Inline-comment state ───────────────────────────────────────
  // Composer position (null = closed). Anchored to the modified
  // editor's content-widget layer via portal in render().
  const [composer, setComposer] = useState<ComposerState | null>(null);
  // DOM node we attach via Monaco's content-widget API; React portals
  // <InlineComposer/> into it so the widget moves with scroll.
  const [composerHost, setComposerHost] = useState<HTMLDivElement | null>(null);
  // Refs onto the live Monaco editors so listeners + decoration calls
  // can find them after mount.
  const modifiedEditorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(
    null,
  );
  const monacoRef = useRef<typeof monaco | null>(null);
  // Hover-line decoration id(s). Tracked so we can replace, not stack.
  const hoverDecoIdsRef = useRef<string[]>([]);
  // Draft-glyph decoration ids. Replaced on every drafts change.
  const draftDecoIdsRef = useRef<string[]>([]);
  // Active content-widget instance — referenced so we can remove it
  // cleanly on close/unmount. Monaco requires the *same* widget
  // object passed to remove that was passed to add.
  const widgetRef = useRef<monaco.editor.IContentWidget | null>(null);

  // ── Mount: capture editor refs ─────────────────────────────────
  const onMount = useCallback(
    (
      diffEditor: monaco.editor.IStandaloneDiffEditor,
      monacoNs: typeof monaco,
    ) => {
      modifiedEditorRef.current = diffEditor.getModifiedEditor();
      monacoRef.current = monacoNs;
    },
    [],
  );

  // ── Drafts → glyph decorations ────────────────────────────────
  // Re-applied whenever the drafts list or the active file changes.
  // We intentionally don't touch the hover glyph here (separate
  // lifecycle); that's managed in the mouse-move handler effect.
  useEffect(() => {
    if (!reviewable) return;
    const editor = modifiedEditorRef.current;
    const m = monacoRef.current;
    if (!editor || !m || !filePath) return;

    const fileDrafts = drafts.filter(
      (d) => d.path === filePath && d.side === "RIGHT",
    );
    const newDecos: monaco.editor.IModelDeltaDecoration[] = fileDrafts.map(
      (d) => ({
        range: new m.Range(d.line, 1, d.line, 1),
        options: {
          isWholeLine: false,
          glyphMarginClassName: "stackd-glyph-draft",
          glyphMarginHoverMessage: { value: "Draft comment — click to edit" },
        },
      }),
    );
    draftDecoIdsRef.current = editor.deltaDecorations(
      draftDecoIdsRef.current,
      newDecos,
    );
  }, [drafts, filePath, reviewable]);

  // ── Hover-glyph + click handling ───────────────────────────────
  // Tracks the most recently hovered line so we can paint a "+"
  // glyph and react to clicks on either glyph (add or edit).
  useEffect(() => {
    if (!reviewable) return;
    const editor = modifiedEditorRef.current;
    const m = monacoRef.current;
    if (!editor || !m || !filePath) return;

    const setHoverDeco = (line: number | null) => {
      if (line == null) {
        hoverDecoIdsRef.current = editor.deltaDecorations(
          hoverDecoIdsRef.current,
          [],
        );
        return;
      }
      hoverDecoIdsRef.current = editor.deltaDecorations(
        hoverDecoIdsRef.current,
        [
          {
            range: new m.Range(line, 1, line, 1),
            options: {
              isWholeLine: false,
              glyphMarginClassName: "stackd-glyph-add",
              glyphMarginHoverMessage: { value: "Add a comment on this line" },
            },
          },
        ],
      );
    };

    const moveSub = editor.onMouseMove((e) => {
      // GUTTER_LINE_NUMBERS = 2; GUTTER_GLYPH_MARGIN = 1 — accept either.
      const t = e.target.type;
      const lineNumber = e.target.position?.lineNumber ?? null;
      if (
        (t === m.editor.MouseTargetType.GUTTER_GLYPH_MARGIN ||
          t === m.editor.MouseTargetType.GUTTER_LINE_NUMBERS) &&
        lineNumber != null
      ) {
        // Skip when this line already has a draft glyph — avoid the
        // visual flicker of the "+" briefly replacing the draft dot.
        const hasDraft = drafts.some(
          (d) =>
            d.path === filePath && d.side === "RIGHT" && d.line === lineNumber,
        );
        if (!hasDraft) setHoverDeco(lineNumber);
        else setHoverDeco(null);
      } else {
        setHoverDeco(null);
      }
    });

    const leaveSub = editor.onMouseLeave(() => {
      setHoverDeco(null);
    });

    const clickSub = editor.onMouseDown((e) => {
      const t = e.target.type;
      const lineNumber = e.target.position?.lineNumber ?? null;
      if (
        (t === m.editor.MouseTargetType.GUTTER_GLYPH_MARGIN ||
          t === m.editor.MouseTargetType.GUTTER_LINE_NUMBERS) &&
        lineNumber != null
      ) {
        const existing = drafts.find(
          (d) =>
            d.path === filePath && d.side === "RIGHT" && d.line === lineNumber,
        );
        setComposer({
          line: lineNumber,
          side: "RIGHT",
          initialBody: existing?.body ?? "",
        });
        setHoverDeco(null);
      }
    });

    return () => {
      moveSub.dispose();
      leaveSub.dispose();
      clickSub.dispose();
      // Don't clear hoverDecoIds here — the next effect run will, and
      // disposing the editor (unmount) drops them anyway.
    };
  }, [drafts, filePath, reviewable]);

  // ── Composer content-widget lifecycle ──────────────────────────
  // We use Monaco's content widget so the anchor moves with scroll
  // automatically; React portals InlineComposer into the host div.
  useEffect(() => {
    if (!composer) {
      if (modifiedEditorRef.current && widgetRef.current) {
        modifiedEditorRef.current.removeContentWidget(widgetRef.current);
        widgetRef.current = null;
      }
      setComposerHost(null);
      return;
    }
    const editor = modifiedEditorRef.current;
    const m = monacoRef.current;
    if (!editor || !m) return;

    const host = document.createElement("div");
    // The host is positioned by Monaco; we just style our portal
    // content. Allow it to overflow the editor's content area.
    host.style.zIndex = "10";
    const widget: monaco.editor.IContentWidget = {
      getId: () => "stackd.inline-composer",
      getDomNode: () => host,
      getPosition: () => ({
        position: { lineNumber: composer.line, column: 1 },
        preference: [
          m.editor.ContentWidgetPositionPreference.BELOW,
          m.editor.ContentWidgetPositionPreference.ABOVE,
        ],
      }),
    };
    editor.addContentWidget(widget);
    widgetRef.current = widget;
    setComposerHost(host);

    return () => {
      editor.removeContentWidget(widget);
      if (widgetRef.current === widget) widgetRef.current = null;
    };
    // Only the line + side belong in the dep list — initialBody is
    // already wired through render and we don't want re-mounting the
    // widget every keystroke.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [composer?.line, composer?.side]);

  // ── Composer callbacks ─────────────────────────────────────────
  const closeComposer = useCallback(() => setComposer(null), []);

  const onSave = useCallback(
    (body: string) => {
      if (!composer || !filePath || !onAddDraft) return;
      onAddDraft({
        path: filePath,
        line: composer.line,
        side: composer.side,
        body,
      });
      setComposer(null);
    },
    [composer, filePath, onAddDraft],
  );

  const onDelete = useCallback(() => {
    if (!composer || !filePath || !onRemoveDraft) return;
    onRemoveDraft({
      path: filePath,
      line: composer.line,
      side: composer.side,
    });
    setComposer(null);
  }, [composer, filePath, onRemoveDraft]);

  // Existing-draft check for the composer's Delete button visibility.
  const composerHasExistingDraft =
    composer && filePath
      ? drafts.some(
          (d) =>
            d.path === filePath &&
            d.side === composer.side &&
            d.line === composer.line,
        )
      : false;

  if (file.binary) return <Placeholder reason="Binary file" />;
  if (file.too_large)
    return <Placeholder reason="File is larger than 1 MB; not loaded." />;

  return (
    <>
      <DiffEditor
        height={height}
        original={file.old_content ?? ""}
        modified={file.new_content ?? ""}
        language={file.language ?? undefined}
        theme={monacoTheme}
        onMount={onMount}
        options={{
          readOnly: true,
          renderSideBySide: true,
          scrollBeyondLastLine: false,
          minimap: { enabled: false },
          wordWrap: "on",
          fontSize: 13,
          // Show the glyph margin so our decorations get a paint slot.
          // Default is hidden in DiffEditor.
          glyphMargin: reviewable,
          // Slightly wider line numbers to fit the glyph + numbers
          // without crowding.
          lineDecorationsWidth: 6,
        }}
      />
      {composer && composerHost && filePath &&
        createPortal(
          <InlineComposer
            path={filePath}
            line={composer.line}
            side={composer.side}
            initialBody={composer.initialBody}
            onSave={onSave}
            onCancel={closeComposer}
            onDelete={composerHasExistingDraft ? onDelete : undefined}
          />,
          composerHost,
        )}
    </>
  );
}

function Placeholder({ reason }: { reason: string }) {
  return (
    <div className="flex h-40 items-center justify-center rounded-md border border-border bg-muted/30 text-sm text-muted-foreground">
      {reason}
    </div>
  );
}
