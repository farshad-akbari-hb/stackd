/**
 * SettingsView — Settings as a top-level screen (Pipeline redesign).
 *
 * Replaces the old modal SettingsDialog entry point. Sectioned cards
 * matching the design source (`pipeline.jsx > SettingsView`): each
 * section has an italic-serif label, then a card with one row per
 * setting. Saves on change (no explicit save button) — matches the
 * design's "edit it and it sticks" feel and matches how the old
 * dialog already worked under the hood (replace() writes immediately).
 *
 * Phase 7 extends this with the design's "tweaks" (branchFont,
 * showSecondary, density). For now it ports every setting from the
 * old dialog so nothing regresses.
 */

import {
  useSettings,
  type BranchFont,
  type LogLevel,
  type MergeStrategy,
} from "@/hooks/useSettings";
import { useTheme, type Theme } from "@/hooks/useTheme";

export function SettingsView() {
  const { theme, setTheme } = useTheme();
  const { settings, update } = useSettings();

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <h2 className="text-[32px] tracking-[-0.5px] text-foreground">Settings</h2>

      <div className="mt-6 flex max-w-2xl flex-col gap-6">
        <Section title="Appearance">
          <Row label="Theme">
            <NativeSelect
              value={theme}
              onChange={(v) => setTheme(v as Theme)}
              options={["system", "light", "dark"]}
            />
          </Row>
        </Section>

        <Section title="Pipeline">
          <Row label="Branch name font">
            <NativeSelect
              value={settings.branchFont}
              onChange={(v) => update({ branchFont: v as BranchFont })}
              options={["mono", "serif"]}
            />
          </Row>
          <Row label="Show PR titles under cards" last>
            <input
              type="checkbox"
              checked={settings.showSecondary}
              onChange={(e) => update({ showSecondary: e.target.checked })}
              className="size-4 accent-primary"
            />
          </Row>
        </Section>

        <Section title="Merge">
          <Row label="Default strategy">
            <NativeSelect
              value={settings.mergeStrategy}
              onChange={(v) => update({ mergeStrategy: v as MergeStrategy })}
              options={["squash", "merge", "rebase"]}
            />
          </Row>
          <Row label="Active-repo poll interval (s)" last>
            <input
              type="number"
              min={1}
              max={3600}
              value={settings.pollIntervalSec}
              onChange={(e) =>
                update({ pollIntervalSec: Number(e.target.value) || 15 })
              }
              className="w-20 rounded-md border border-border bg-background px-2 py-1 text-right font-mono text-[12px] text-foreground outline-none focus:border-primary"
            />
          </Row>
        </Section>

        <Section title="Daemon">
          <Row label="Log level" last>
            <NativeSelect
              value={settings.logLevel}
              onChange={(v) => update({ logLevel: v as LogLevel })}
              options={["error", "warn", "info", "debug", "trace"]}
            />
          </Row>
        </Section>

        <Section title="GitHub">
          {/* Read-only info row. The daemon picks a token at startup
              and logs which source it used at INFO level — there's
              nothing to toggle here, but the info row keeps the
              precedence rule discoverable so users can isolate the
              daemon's API quota from their interactive `gh` traffic
              without spelunking the docs. */}
          <div className="flex flex-col gap-1.5 px-4 py-3 text-[13px]">
            <span className="text-foreground">Token source</span>
            <span className="text-[12px] leading-relaxed text-muted-foreground">
              The daemon reads{" "}
              <span className="font-mono text-foreground">STACKD_GITHUB_TOKEN</span>{" "}
              first, falling back to{" "}
              <span className="font-mono text-foreground">gh auth token</span>.
              Set the env var to a separate PAT so stackd's GitHub API
              quota stays isolated from your terminal{" "}
              <span className="font-mono">gh</span> usage — useful when
              merging or running heavy review traffic.
            </span>
          </div>
        </Section>

        <Section title="Danger zone">
          <label className="flex cursor-pointer items-start gap-3 px-4 py-3 text-[13px]">
            <input
              type="checkbox"
              checked={settings.enableRealMerges}
              onChange={(e) => update({ enableRealMerges: e.target.checked })}
              className="mt-0.5 size-4 accent-primary"
            />
            <span className="flex flex-col gap-1">
              <span className="font-medium text-foreground">
                Enable real merges
              </span>
              <span className="text-[12px] leading-relaxed text-muted-foreground">
                When off, "Merge stack" routes through a recording mock — no
                GitHub API calls happen. With this on, the merge driver hits
                <span className="font-mono"> gh pr merge</span> /
                <span className="font-mono"> gs repo sync</span> /
                <span className="font-mono"> git push</span> for real. The
                confirmation dialog still gates each run.
              </span>
            </span>
          </label>
        </Section>
      </div>
    </div>
  );
}

/* ─── building blocks ───────────────────────────────────── */

function Section({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2.5">
      <h3 className="font-serif text-[17px] italic font-normal text-muted-foreground">
        {title}
      </h3>
      <div className="overflow-hidden rounded-lg border border-border bg-card">
        {children}
      </div>
    </section>
  );
}

function Row({
  label,
  children,
  last,
}: {
  label: string;
  children: React.ReactNode;
  last?: boolean;
}) {
  return (
    <div
      className={
        "flex items-center justify-between gap-4 px-4 py-[13px] text-[13.5px] text-foreground " +
        (last ? "" : "border-b border-border-soft")
      }
    >
      <span>{label}</span>
      {children}
    </div>
  );
}

function NativeSelect({
  value,
  onChange,
  options,
}: {
  value: string;
  onChange: (v: string) => void;
  options: string[];
}) {
  return (
    <select
      value={value}
      onChange={(e) => onChange(e.target.value)}
      className="rounded-md border border-border bg-background px-2 py-1 font-mono text-[12px] text-muted-foreground outline-none focus:border-primary"
    >
      {options.map((o) => (
        <option key={o} value={o}>
          {o}
        </option>
      ))}
    </select>
  );
}
