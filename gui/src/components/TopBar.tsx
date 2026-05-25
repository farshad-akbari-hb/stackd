/**
 * TopBar — title + status badge + theme toggle + settings button.
 *
 * Layout-stable, lives above the two-column body. Owns the Settings
 * dialog state.
 */

import { useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";

import { SettingsDialog } from "@/components/SettingsDialog";
import { useTheme } from "@/hooks/useTheme";
import type { DaemonStatus } from "@/ipc";

interface TopBarProps {
  status: DaemonStatus;
  version: string;
}

export function TopBar({ status, version }: TopBarProps) {
  const { theme, cycle } = useTheme();
  const [settingsOpen, setSettingsOpen] = useState(false);

  return (
    <header className="flex h-14 items-center gap-3 border-b border-border bg-background px-4">
      <h1 className="text-base font-semibold tracking-tight">stackd</h1>
      <Badge variant="secondary">{version}</Badge>
      <StatusBadge status={status} />
      <div className="ml-auto flex items-center gap-2">
        <Button size="sm" variant="ghost" onClick={cycle} aria-label="Cycle theme">
          {theme === "dark" ? "🌙" : theme === "light" ? "☀️" : "🌗"}
        </Button>
        <Separator orientation="vertical" className="h-6" />
        <Button size="sm" variant="ghost" onClick={() => setSettingsOpen(true)}>
          Settings
        </Button>
      </div>
      <SettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} />
    </header>
  );
}

function StatusBadge({ status }: { status: DaemonStatus }) {
  if (status === "connected") return <Badge>connected</Badge>;
  if (status === "connecting") return <Badge variant="secondary">connecting…</Badge>;
  return <Badge variant="destructive">disconnected</Badge>;
}
