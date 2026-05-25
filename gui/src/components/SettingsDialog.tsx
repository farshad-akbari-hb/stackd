/**
 * SettingsDialog — first cut. Per IMPLEMENTATION-PLAN.md §3 Week 3:
 * "default merge strategy, polling overrides, log level."
 *
 * For v0.1 these are local-only (localStorage). M2 wires them through
 * to daemon-side config via a `settings.set` IPC.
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

interface Settings {
  mergeStrategy: "squash" | "merge" | "rebase";
  pollIntervalSec: number;
  logLevel: "error" | "warn" | "info" | "debug" | "trace";
}

const DEFAULTS: Settings = {
  mergeStrategy: "squash",
  pollIntervalSec: 15,
  logLevel: "info",
};

const STORAGE_KEY = "stackd:settings";

function loadSettings(): Settings {
  if (typeof window === "undefined") return DEFAULTS;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULTS;
    return { ...DEFAULTS, ...(JSON.parse(raw) as Partial<Settings>) };
  } catch {
    return DEFAULTS;
  }
}

interface SettingsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function SettingsDialog({ open, onOpenChange }: SettingsDialogProps) {
  const { theme, setTheme } = useTheme();
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [pending, setPending] = useState<Settings>(settings);

  useEffect(() => {
    if (open) setPending(settings);
  }, [open, settings]);

  const save = useCallback(() => {
    setSettings(pending);
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(pending));
    onOpenChange(false);
  }, [pending, onOpenChange]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Settings</DialogTitle>
          <DialogDescription>
            Local preferences. Daemon-side config arrives in M2.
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
                setPending({ ...pending, mergeStrategy: e.target.value as Settings["mergeStrategy"] })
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
                setPending({ ...pending, logLevel: e.target.value as Settings["logLevel"] })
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
