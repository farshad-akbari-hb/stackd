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
 */

import { useEffect } from "react";

import { DiffEditor } from "@monaco-editor/react";
import type { FileDiff } from "@/ipc";
import { useTheme } from "@/hooks/useTheme";

interface DiffViewerProps {
  file: FileDiff;
  height?: string | number;
}

export function DiffViewer({ file, height = "60vh" }: DiffViewerProps) {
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

  useEffect(() => {
    // Nothing to do — @monaco-editor/react handles instance lifecycle
    // tied to its own key/mount.
  }, []);

  if (file.binary) return <Placeholder reason="Binary file" />;
  if (file.too_large)
    return <Placeholder reason="File is larger than 1 MB; not loaded." />;

  return (
    <DiffEditor
      height={height}
      original={file.old_content ?? ""}
      modified={file.new_content ?? ""}
      language={file.language ?? undefined}
      theme={monacoTheme}
      options={{
        readOnly: true,
        renderSideBySide: true,
        scrollBeyondLastLine: false,
        minimap: { enabled: false },
        wordWrap: "on",
        fontSize: 13,
      }}
    />
  );
}

function Placeholder({ reason }: { reason: string }) {
  return (
    <div className="flex h-40 items-center justify-center rounded-md border border-border bg-muted/30 text-sm text-muted-foreground">
      {reason}
    </div>
  );
}
