import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";

/**
 * M0 Day 0 smoke surface.
 *
 * Renders a single shadcn <Button> + <Badge> to prove that:
 *   - Tauri 2 builds and opens a window
 *   - Vite + React 19 + Tailwind v4 pipeline is wired
 *   - shadcn/ui components import via @/* alias
 *
 * Real UI starts in M0 Day 1 (Phase 2) with the daemon ping demo.
 */
function App() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-6 bg-background text-foreground">
      <div className="flex items-center gap-3">
        <h1 className="text-2xl font-semibold tracking-tight">stackd</h1>
        <Badge variant="secondary">v0.0.0 · M0 Day 0</Badge>
      </div>
      <p className="text-muted-foreground">Foundation scaffold. Click below to confirm the renderer is live.</p>
      <Button onClick={() => console.log("hello stackd")}>Hello stackd</Button>
    </main>
  );
}

export default App;
