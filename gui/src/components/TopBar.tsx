/**
 * TopBar — Pipeline design.
 *
 * Layout:
 *   [☰] [Logo] [Stackd]                              [Search ⌘K]
 *
 * The optional sidebar-toggle button on the far left collapses /
 * expands the main sidebar via the `stackd:toggle-sidebar` window
 * event (App.tsx wires that to the ResizablePanel's imperative API).
 * The icon direction flips based on the current state so the user
 * has a clear affordance.
 *
 * Onboarding's early-return mounts <TopBar /> without the
 * `sidebarCollapsed` prop — the toggle then doesn't render, since
 * there's no sidebar to control in that path.
 */

import { Button } from "@/components/ui/button";
import { PipeLogo } from "@/components/PipeLogo";

const OPEN_PALETTE_EVENT = "stackd:open-palette";
const TOGGLE_SIDEBAR_EVENT = "stackd:toggle-sidebar";

interface TopBarProps {
  /** Pass to surface the sidebar-collapse toggle. Undefined hides it
   *  (used by the onboarding screen where no sidebar exists). */
  sidebarCollapsed?: boolean;
  /** Rendered just before the Search button. App.tsx puts the
   *  RateLimitChip here; other contexts (e.g. onboarding) leave it
   *  empty. Kept as a slot so the TopBar stays ignorant of which
   *  indicators are mounted. */
  rightSlot?: React.ReactNode;
}

export function TopBar({ sidebarCollapsed, rightSlot }: TopBarProps = {}) {
  const showToggle = sidebarCollapsed !== undefined;
  return (
    <header className="flex h-12 items-center gap-2 border-b border-border-soft bg-background px-3">
      {showToggle && (
        <button
          type="button"
          onClick={() =>
            window.dispatchEvent(new CustomEvent(TOGGLE_SIDEBAR_EVENT))
          }
          aria-label={sidebarCollapsed ? "Show sidebar" : "Hide sidebar"}
          title={sidebarCollapsed ? "Show sidebar (drag handle also works)" : "Hide sidebar"}
          className="inline-flex size-7 items-center justify-center rounded-md text-muted-foreground hover:bg-card hover:text-foreground"
        >
          <SidebarIcon collapsed={sidebarCollapsed} />
        </button>
      )}

      <div className="flex items-center gap-2.5 pl-1 text-foreground">
        {/* `text-primary` resolves to the accent (Pipeline maps primary→brand) */}
        <span className="text-primary">
          <PipeLogo color="currentColor" />
        </span>
        <span className="text-[15px] font-semibold tracking-[-0.3px]">Stackd</span>
      </div>

      <div className="flex-1" />

      {rightSlot}

      <Button
        size="sm"
        variant="outline"
        className="gap-2 border-border-soft bg-secondary text-muted-foreground"
        onClick={() =>
          window.dispatchEvent(new CustomEvent(OPEN_PALETTE_EVENT))
        }
      >
        Search
        <span className="font-mono text-[10px] text-ink-faint">⌘K</span>
      </Button>
    </header>
  );
}

/** 14×14 icon. Rectangle with a vertical bar; the bar's side flips
 *  to indicate which way the toggle will go. */
function SidebarIcon({ collapsed }: { collapsed: boolean }) {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 14 14"
      fill="none"
      aria-hidden="true"
    >
      <rect
        x="1.5"
        y="2.5"
        width="11"
        height="9"
        rx="1.5"
        stroke="currentColor"
        strokeWidth="1.2"
      />
      {/* The bar sits flush with the rectangle's left edge by default
        * (sidebar shown). When collapsed, flip it to indicate that
        * clicking will reveal the sidebar from the left. */}
      <line
        x1={collapsed ? 4 : 5}
        y1="2.5"
        x2={collapsed ? 4 : 5}
        y2="11.5"
        stroke="currentColor"
        strokeWidth="1.2"
      />
    </svg>
  );
}

export { OPEN_PALETTE_EVENT, TOGGLE_SIDEBAR_EVENT };
