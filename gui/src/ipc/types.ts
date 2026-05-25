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
