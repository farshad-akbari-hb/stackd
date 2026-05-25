/**
 * SettingsDialog — first cut. Per IMPLEMENTATION-PLAN.md §3 Week 3:
 * "default merge strategy, polling overrides, log level."
 *
 * v0.1 → v1.0: locally-persisted via useSettings (localStorage).
 * Daemon-side respect is M2 deferral D14; today these only affect
 * the React side (merge strategy + enableRealMerges + theme).
 */

import { useCallback, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useTheme, type Theme } from "@/hooks/useTheme";
import { useSettings, type LogLevel, type MergeStrategy, type Settings } from "@/hooks/useSettings";

interface SettingsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function SettingsDialog({ open, onOpenChange }: SettingsDialogProps) {
  const { theme, setTheme } = useTheme();
  const { settings, replace } = useSettings();
  const [pending, setPending] = useState<Settings>(settings);

  useEffect(() => {
    if (open) setPending(settings);
  }, [open, settings]);

  const save = useCallback(() => {
    replace(pending);
    onOpenChange(false);
  }, [pending, replace, onOpenChange]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Settings</DialogTitle>
          <DialogDescription>
            Local preferences. Daemon-side config arrives in a later release.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-4 py-2">
          <Row label="Theme">
            <ThemePicker value={theme} onChange={setTheme} />
          </Row>

          <Row label="Default merge strategy">
            <select
              value={pending.mergeStrategy}
              onChange={(e) =>
                setPending({ ...pending, mergeStrategy: e.target.value as MergeStrategy })
              }
              className="rounded-md border border-border bg-background px-2 py-1 text-sm"
            >
              <option value="squash">squash</option>
              <option value="merge">merge</option>
              <option value="rebase">rebase</option>
            </select>
          </Row>

          <Row label="Active-repo poll interval (s)">
            <input
              type="number"
              min={1}
              max={3600}
              value={pending.pollIntervalSec}
              onChange={(e) =>
                setPending({ ...pending, pollIntervalSec: Number(e.target.value) || 15 })
              }
              className="w-24 rounded-md border border-border bg-background px-2 py-1 text-sm"
            />
          </Row>

          <Row label="Log level">
            <select
              value={pending.logLevel}
              onChange={(e) =>
                setPending({ ...pending, logLevel: e.target.value as LogLevel })
              }
              className="rounded-md border border-border bg-background px-2 py-1 text-sm"
            >
              {["error", "warn", "info", "debug", "trace"].map((l) => (
                <option key={l} value={l}>
                  {l}
                </option>
              ))}
            </select>
          </Row>

          <div className="mt-2 flex flex-col gap-2 rounded-md border border-destructive/40 bg-destructive/5 p-3">
            <label className="flex items-start gap-2 text-sm">
              <input
                type="checkbox"
                className="mt-1"
                checked={pending.enableRealMerges}
                onChange={(e) =>
                  setPending({ ...pending, enableRealMerges: e.target.checked })
                }
              />
              <span className="flex flex-col gap-1">
                <span className="font-medium">Enable real merges</span>
                <span className="text-xs text-muted-foreground">
                  When off, "Merge stack" routes through a recording mock —
                  no GitHub API calls happen. Turn this on to actually merge
                  PRs via `gh pr merge`, `gs repo sync`, etc. You'll still
                  see a confirmation dialog with the full call sequence
                  before anything irreversible runs.
                </span>
              </span>
            </label>
          </div>
        </div>

        <DialogFooter>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button onClick={save}>Save</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="text-sm text-muted-foreground">{label}</span>
      {children}
    </div>
  );
}

function ThemePicker({
  value,
  onChange,
}: {
  value: Theme;
  onChange: (theme: Theme) => void;
}) {
  return (
    <select
      value={value}
      onChange={(e) => onChange(e.target.value as Theme)}
      className="rounded-md border border-border bg-background px-2 py-1 text-sm"
    >
      <option value="system">system</option>
      <option value="light">light</option>
      <option value="dark">dark</option>
    </select>
  );
}
