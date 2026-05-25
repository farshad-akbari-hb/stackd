/**
 * TopBar — Pipeline design.
 *
 * Logo + "Stackd" wordmark on the left; flex spacer; Search/⌘K button
 * on the right. The previous status badge moved to the sidebar's user
 * pill (matching the design); theme + Settings moved to the Settings
 * screen reachable from the sidebar Views nav.
 *
 * The Search button dispatches a window CustomEvent that CommandPalette
 * listens for. That avoids lifting the palette's open-state up through
 * App.tsx — same pattern shadcn's open-via-keyboard already uses.
 */

import { Button } from "@/components/ui/button";
import { PipeLogo } from "@/components/PipeLogo";

const OPEN_PALETTE_EVENT = "stackd:open-palette";

export function TopBar() {
  return (
    <header className="flex h-12 items-center gap-3 border-b border-border-soft bg-background px-5">
      <div className="flex items-center gap-2.5 text-foreground">
        {/* `text-primary` resolves to the accent (Pipeline maps primary→brand) */}
        <span className="text-primary">
          <PipeLogo color="currentColor" />
        </span>
        <span className="text-[15px] font-semibold tracking-[-0.01em]">Stackd</span>
      </div>

      <div className="flex-1" />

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

export { OPEN_PALETTE_EVENT };
