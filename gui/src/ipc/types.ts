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

/* ---- Stack model — generated from shared/src/stack.rs via ts-rs.
       Don't edit those types here; re-run `cargo test -p stackd-shared`. */

export type { Branch } from "./generated/Branch";
export type { Stack } from "./generated/Stack";
export type { RepoSummary } from "./generated/RepoSummary";
export type { RepoList } from "./generated/RepoList";
export type { PullRequest } from "./generated/PullRequest";
export type { ChecksCounts } from "./generated/ChecksCounts";
export type { BranchCommit } from "./generated/BranchCommit";
export type { PrState } from "./generated/PrState";
export type { CiState } from "./generated/CiState";
export type { MergeableState } from "./generated/MergeableState";
export type { FileDiff } from "./generated/FileDiff";
export type { FileStatus } from "./generated/FileStatus";
export type { DiffMode } from "./generated/DiffMode";
export type { ReviewThread } from "./generated/ReviewThread";
export type { ReviewComment } from "./generated/ReviewComment";
export type { ReviewEvent } from "./generated/ReviewEvent";
export type { DraftComment } from "./generated/DraftComment";
export type { MergeHistoryEntry } from "./generated/MergeHistoryEntry";
export type { MergedPrEntry } from "./generated/MergedPrEntry";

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

/* ---- Merge types (mirrors daemon/src/merge/) ---- */

export interface MergeRequest {
  bottom_pr_number: number;
  bottom_branch: string;
  trunk: string;
  /** "squash" | "merge" | "rebase" */
  strategy: string;
  use_mock: boolean;
  mock_dependents: number[];
}

export interface MergeReport {
  merged_pr: number;
  retargeted_prs: number[];
  deleted_branch: string;
}

/**
 * Variant-tagged MockCall as Rust's serde serializes the enum. Unit
 * variants come through as bare strings; data variants as
 * `{ "VariantName": { ...payload } }`.
 */
export type MockCall =
  | "GsRepoSync"
  | "GsStackRestack"
  | "GsStackSubmit"
  | { GhMerge: { number: number; strategy: string } }
  | { GhListDependents: { base: string } }
  | { GhRetargetPr: { number: number; new_base: string } }
  | { GitDeleteRemoteBranch: { branch: string } };

export type MergeHappyPathResult =
  | { mode: "mock"; report: MergeReport; calls: MockCall[] }
  | { mode: "real"; report: MergeReport };
