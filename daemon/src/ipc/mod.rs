//! IPC subsystem.
//!
//! Module layout:
//!   - `protocol`   wire types (Request/Response/Notification + RpcError).
//!   - `events`     in-process broadcast bus.
//!   - `methods`    per-method handlers + dispatch.
//!   - `connection` per-socket reader + writer.
//!   - `server`     the UnixListener loop.
//!
//! All re-exports flow through here so other crates see a small API
//! surface.

pub mod connection;
pub mod events;
pub mod methods;
pub mod protocol;
pub mod server;

pub use events::{Event, EventBus};
pub use server::Server;
