/**
 * Shape of payloads exchanged with the daemon via Tauri commands.
 *
 * These mirror the Rust types in `daemon/src/ipc/protocol.rs`. In M0
 * Day 2 we will generate this file from the shared/ crate via ts-rs;
 * for Day 1 we hand-maintain it.
 */

export type DaemonStatus = "connecting" | "connected" | "disconnected";

export interface PingResult {
  server_time_ms: number;
  daemon_version: string;
}

export interface SubscribeResult {
  subscription_id: string;
}

export interface DaemonEvent<TData = unknown> {
  subscription_id: string;
  channel: string;
  data: TData;
}

export interface TestTickData {
  count: number;
}

/* ---- Stack model (mirrors shared/src/stack.rs) ---- */

export interface Branch {
  name: string;
  parent: string | null;
  children: string[];
  is_current: boolean;
}

export interface Stack {
  repo_path: string;
  trunk: string;
  branches: Branch[];
}

export interface StackUpdatedData {
  repo_path: string;
  trunk?: string;
  branch_count?: number;
  error?: string;
}

export interface ReposSetResult {
  path: string;
}

/* ---- Restack types (mirrors daemon/src/restack/state.rs) ---- */

export interface ConflictFile {
  path: string;
  base: string | null;
  ours: string | null;
  theirs: string | null;
}

export type RestackState =
  | { kind: "idle" }
  | { kind: "conflict"; files: ConflictFile[] }
  | { kind: "error"; message: string };

export interface RestackResolveResult {
  remaining_conflicts: number;
}

export interface RestackContinueResult {
  exit_code: number;
  stderr: string;
}
