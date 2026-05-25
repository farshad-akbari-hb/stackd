//! stackd-daemon entry point.
//!
//! M0 Day 0 stub: this only prints version + ipc-info and exits. The
//! actual IPC server lands in M0 Day 1 (Phase 2). See
//! IMPLEMENTATION-PLAN.md §2 and DESIGN.md §3.

use stackd_shared::version;

fn main() {
    println!("stackd-daemon {} (shared crate v{})", env!("CARGO_PKG_VERSION"), version());
    println!("M0 Day 0 stub. IPC server not yet implemented.");
}
