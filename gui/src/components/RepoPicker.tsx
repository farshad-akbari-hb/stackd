/**
 * RepoPicker — minimal Day 2 affordance to point the daemon at a repo.
 *
 * Replaced in M1 by the full repo sidebar + native file dialog. Here
 * it's just an input + button that calls repos.set on submit.
 */

import { useCallback, useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

interface RepoPickerProps {
  initialPath?: string;
  onSelect: (path: string) => Promise<void>;
  disabled?: boolean;
}

export function RepoPicker({ initialPath = "", onSelect, disabled }: RepoPickerProps) {
  const [path, setPath] = useState(initialPath);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      await onSelect(path);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [path, onSelect]);

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <Input
          value={path}
          onChange={(e) => setPath(e.target.value)}
          placeholder="/path/to/git-spice-tracked-repo"
          spellCheck={false}
          disabled={disabled || busy}
        />
        <Button onClick={submit} disabled={disabled || busy || !path.trim()}>
          Set repo
        </Button>
      </div>
      {error && <p className="text-xs text-destructive">{error}</p>}
    </div>
  );
}
