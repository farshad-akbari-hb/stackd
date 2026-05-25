/**
 * PrDetail — diff viewer for one selected branch in the stack.
 *
 * Layout:
 *   ┌────────────────────────────────────────────────────────────┐
 *   │ header: branch name · vs-parent / cumulative toggle        │
 *   ├──────────────┬─────────────────────────────────────────────┤
 *   │ FileTree     │ DiffViewer (Monaco)                          │
 *   └──────────────┴─────────────────────────────────────────────┘
 *
 * vs_parent diffs against the branch's parent in the gs stack;
 * cumulative diffs against the trunk.
 */

import { useCallback, useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ConversationTab } from "@/components/ConversationTab";
import { DiffViewer } from "@/components/DiffViewer";
import { FileTree } from "@/components/FileTree";
import {
  useDaemon,
  type Branch,
  type DiffMode,
  type FileDiff,
  type Stack,
} from "@/ipc";

interface PrDetailProps {
  stack: Stack;
  branch: Branch;
}

export function PrDetail({ stack, branch }: PrDetailProps) {
  const { prDiff } = useDaemon();
  const [mode, setMode] = useState<DiffMode>("vs_parent");
  const [files, setFiles] = useState<FileDiff[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const fetchDiff = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const against =
        mode === "vs_parent" ? branch.parent ?? stack.trunk : stack.trunk;
      const result = await prDiff(branch.name, against, mode);
      setFiles(result);
      setSelected(0);
    } catch (err) {
      setError(String(err));
      setFiles(null);
    } finally {
      setLoading(false);
    }
  }, [branch.name, branch.parent, stack.trunk, mode, prDiff]);

  useEffect(() => {
    void fetchDiff();
  }, [fetchDiff]);

  return (
    <article className="flex h-full flex-col rounded-lg border border-border bg-card">
      <header className="flex items-center gap-3 border-b border-border px-4 py-3">
        <h2 className="font-mono text-sm font-semibold">{branch.name}</h2>
        {branch.pr && (
          <a
            href={branch.pr.url}
            target="_blank"
            rel="noopener noreferrer"
            className="text-xs text-muted-foreground hover:underline"
          >
            #{branch.pr.number}
          </a>
        )}
        <Badge variant={mode === "vs_parent" ? "default" : "outline"} className="ml-auto">
          <button
            onClick={() => setMode("vs_parent")}
            disabled={mode === "vs_parent"}
            className="text-inherit"
          >
            vs parent
          </button>
        </Badge>
        <Badge variant={mode === "cumulative" ? "default" : "outline"}>
          <button
            onClick={() => setMode("cumulative")}
            disabled={mode === "cumulative"}
            className="text-inherit"
          >
            cumulative
          </button>
        </Badge>
        <Button size="sm" variant="ghost" onClick={fetchDiff} disabled={loading}>
          {loading ? "…" : "↻"}
        </Button>
      </header>

      <Tabs defaultValue="files" className="flex flex-1 flex-col overflow-hidden">
        <TabsList className="mx-3 mt-2 self-start">
          <TabsTrigger value="files">Files</TabsTrigger>
          <TabsTrigger value="conversation">Conversation</TabsTrigger>
        </TabsList>
        <TabsContent value="files" className="flex-1 overflow-hidden">
      {error ? (
        <div className="p-4 text-sm text-destructive">{error}</div>
      ) : !files ? (
        <Skeleton />
      ) : (
        <div className="grid h-full grid-cols-[20rem_1fr] overflow-hidden">
          <div className="overflow-y-auto border-r border-border">
            <FileTree files={files} selected={selected} onSelect={setSelected} />
          </div>
          <div className="overflow-hidden">
            {files[selected] ? (
              <DiffViewer file={files[selected]} height="100%" />
            ) : (
              <Empty />
            )}
          </div>
        </div>
      )}
        </TabsContent>
        <TabsContent value="conversation" className="flex-1 overflow-y-auto p-3">
          {branch.pr ? (
            <ConversationTab
              owner="mock"
              repo="mock"
              prNumber={branch.pr.number}
            />
          ) : (
            <p className="text-sm text-muted-foreground">
              No PR associated with this branch.
            </p>
          )}
        </TabsContent>
      </Tabs>
    </article>
  );
}

function Skeleton() {
  return (
    <div className="flex flex-1 items-center justify-center p-12 text-sm text-muted-foreground">
      Loading diff…
    </div>
  );
}

function Empty() {
  return (
    <div className="flex h-full items-center justify-center text-sm text-muted-foreground">
      Select a file.
    </div>
  );
}
