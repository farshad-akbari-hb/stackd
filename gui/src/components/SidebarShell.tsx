/**
 * SidebarShell — Pipeline-redesign left rail.
 *
 * Three vertical sections:
 *   1. "Repository" overline (with a small + shortcut to the
 *      Add-repository screen) + the RepoSidebar cards
 *   2. "Views" overline + nav buttons (Stack / Review / History /
 *      Conflict / Settings / Add repository)
 *   3. User pill pinned to the bottom — daemon connection status
 *
 * The width (208px) matches the Pipeline source's `sidebarWidth: 208`.
 *
 * Adding a repo no longer happens inline in this rail — that's the
 * Add-repository screen's job (renamed from "Empty state"). The
 * sidebar's + shortcut just routes there.
 */

import type { DaemonStatus } from "@/ipc";
import { RepoSidebar } from "@/components/RepoSidebar";

export type Screen =
  | "stack"
  | "review"
  | "history"
  | "conflict"
  | "settings"
  | "empty";

export const NAV_ITEMS: { id: Screen; label: string }[] = [
  { id: "stack", label: "Stack" },
  { id: "review", label: "Review" },
  { id: "history", label: "History" },
  { id: "conflict", label: "Conflict" },
  { id: "settings", label: "Settings" },
  { id: "empty", label: "Add repository" },
];

interface SidebarShellProps {
  screen: Screen;
  onScreen: (screen: Screen) => void;
  status: DaemonStatus;
}

export function SidebarShell({ screen, onScreen, status }: SidebarShellProps) {
  return (
    <aside className="flex h-full flex-col border-r border-border-soft bg-background">
      {/* Repository section. Design padding: 16 / 16 / 8 (top / lr / bottom). */}
      <div className="flex flex-col gap-3 px-4 pt-4 pb-2">
        <div className="flex items-center justify-between">
          <Overline>Repository</Overline>
          <button
            type="button"
            onClick={() => onScreen("empty")}
            aria-label="Add repository"
            title="Add a repository"
            className="-mr-1 inline-flex size-5 items-center justify-center rounded text-ink-faint hover:bg-card hover:text-foreground"
          >
            +
          </button>
        </div>
        <RepoSidebar />
      </div>

      {/* Views nav — flex-1 so it expands and the user-pill sticks to bottom */}
      <nav className="flex flex-1 flex-col gap-0.5 overflow-y-auto px-2.5 py-2">
        <Overline className="px-2 pt-2 pb-1">Views</Overline>
        {NAV_ITEMS.map((n) => {
          const active = screen === n.id;
          return (
            <button
              key={n.id}
              onClick={() => onScreen(n.id)}
              className={
                // Design: padding 7px 10px, borderRadius 6px.
                "w-full rounded-md border px-2.5 py-[7px] text-left text-[13px] transition-colors " +
                (active
                  ? "border-border-soft bg-card font-semibold text-foreground"
                  : "border-transparent text-muted-foreground hover:bg-card hover:text-foreground")
              }
            >
              {n.label}
            </button>
          );
        })}
      </nav>

      {/* User pill — daemon status */}
      <UserPill status={status} />
    </aside>
  );
}

function Overline({
  children,
  className = "",
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={
        "font-mono text-[10px] font-medium tracking-[0.06em] text-ink-faint uppercase " +
        className
      }
    >
      {children}
    </div>
  );
}

function UserPill({ status }: { status: DaemonStatus }) {
  // We don't yet surface a real user identity from the daemon; "you"
  // is a placeholder. The status line below is live.
  const label =
    status === "connected"
      ? "connected"
      : status === "connecting"
        ? "connecting…"
        : "disconnected";
  const dot =
    status === "connected"
      ? "bg-success"
      : status === "connecting"
        ? "bg-warning"
        : "bg-destructive";
  return (
    <div className="flex items-center gap-2.5 border-t border-border-soft px-3.5 py-3">
      <div className="flex size-[26px] items-center justify-center rounded-full bg-primary text-[12px] font-semibold text-primary-foreground">
        y
      </div>
      <div className="flex min-w-0 flex-col">
        <span className="text-[12px] font-semibold text-foreground">you</span>
        <span className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
          <span className={"inline-block size-1.5 rounded-full " + dot} />
          {label}
        </span>
      </div>
    </div>
  );
}
