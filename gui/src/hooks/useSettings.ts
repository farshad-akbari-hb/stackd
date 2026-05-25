/**
 * useSettings — single source of truth for user preferences.
 *
 * Persists to localStorage. Cross-tab updates aren't a thing in Tauri
 * (one window), so this is intentionally simple: read on mount, write
 * on update, broadcast to any other hook instances in the same window
 * via a CustomEvent.
 *
 * SettingsView (Settings screen) edits these; App + ConflictView etc. read them.
 */

import { useCallback, useEffect, useState } from "react";

export type MergeStrategy = "squash" | "merge" | "rebase";
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";
/** From the Pipeline design's Tweaks panel. */
export type BranchFont = "mono" | "serif";

export interface Settings {
  mergeStrategy: MergeStrategy;
  pollIntervalSec: number;
  logLevel: LogLevel;
  /**
   * Off by default. When true, the "Merge stack" button issues real
   * gh / gs / git calls instead of routing through the recording
   * mock. The confirmation dialog (MergeConfirmDialog) is the second
   * line of defence — even with this on, the user must explicitly
   * confirm each merge.
   */
  enableRealMerges: boolean;
  /**
   * Pipeline visualization tweak: how to render branch names in the
   * timeline cards. Mono = Geist Mono (default, IDE-feeling); serif
   * = Instrument Serif italic (more editorial).
   */
  branchFont: BranchFont;
  /**
   * Pipeline visualization tweak: render PR title + meta lines under
   * each branch card. Off makes the timeline more compact.
   */
  showSecondary: boolean;
}

export const DEFAULTS: Settings = {
  mergeStrategy: "squash",
  pollIntervalSec: 15,
  logLevel: "info",
  enableRealMerges: false,
  branchFont: "mono",
  showSecondary: true,
};

const STORAGE_KEY = "stackd:settings";
const CHANGE_EVENT = "stackd:settings:changed";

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

export function useSettings(): {
  settings: Settings;
  update: (patch: Partial<Settings>) => void;
  replace: (next: Settings) => void;
} {
  const [settings, setSettings] = useState<Settings>(loadSettings);

  // Listen for in-window changes so multiple components stay in sync.
  useEffect(() => {
    const handler = () => setSettings(loadSettings());
    window.addEventListener(CHANGE_EVENT, handler);
    return () => window.removeEventListener(CHANGE_EVENT, handler);
  }, []);

  const replace = useCallback((next: Settings) => {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    setSettings(next);
    window.dispatchEvent(new CustomEvent(CHANGE_EVENT));
  }, []);

  const update = useCallback(
    (patch: Partial<Settings>) => {
      replace({ ...loadSettings(), ...patch });
    },
    [replace],
  );

  return { settings, update, replace };
}
