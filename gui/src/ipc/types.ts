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
  /** Set when `restack.continue` finished the rebase cleanly AND we
   *  detected a parked stack-merge op for the repo — the daemon
   *  auto-spawns its resume. The GUI uses this to stay in the merge-
   *  progress sheet instead of routing back to the standalone restack
   *  finished UX. */
  resumed_merge_op?: string | null;
}

export interface MergeAbortResult {
  aborted: boolean;
}

/* ---- Merge event payloads (channel-tagged) ----
   The daemon publishes a handful of `merge.*` channels; these are the
   shapes the GUI cares about. Each is what arrives in
   `DaemonEvent<T>.data` for the matching channel. */

export interface MergeStepEvent {
  op_id: string;
  branch?: string;
  state?: string;
  phase?: string;
}

export interface MergeConflictPausedEvent {
  op_id: string;
  branch?: string;
  pr_number?: number;
  seq?: number;
  /** Set on republish during multi-file conflict walks. */
  remaining_unmerged?: number;
  /** True when the daemon re-emitted this event from recovery, not
   *  from a fresh pause. UI can use it to mute toast spam. */
  recovered?: boolean;
}

export interface MergeResumedEvent {
  op_id: string;
}

export interface MergeAbortedEvent {
  op_id: string;
}

export interface MergeFailedEvent {
  op_id: string;
  branch?: string;
  error?: string;
  /** "resume" when the failure happened inside an auto-spawned resume
   *  (the normal foreground path doesn't carry phase). */
  phase?: string;
}

export interface MergeCompletedEvent {
  op_id?: string;
  pr?: number;
  use_mock?: boolean;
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
