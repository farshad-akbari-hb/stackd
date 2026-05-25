//! Invariant tests for the merge driver.
//!
//! Mirrors DESIGN.md §12. Today covers INV-1 and INV-2; the FSM and
//! lock-related invariants (INV-3 onwards) get tests when their
//! subsystems land in M3.
//!
//! Builds with `cargo test -p stackd-daemon`; no special features.

#![cfg(test)]

use std::path::PathBuf;

use super::{
    driver::{merge_stack, CancelToken, StackMergeRequest},
    lock::MockLabelAdapter,
    run_happy_path, CallRecorder, MergeRequest, MockCall, MockGh, MockGs,
};
use crate::ipc::EventBus;
use crate::journal::Journal;

/// INV-1: the merge driver code MUST NOT pass `--delete-branch` to
/// `gh pr merge`. We rely on a separate, ordered `git push --delete`
/// step that runs AFTER all dependents have been retargeted. Failing
/// this invariant means GitHub may auto-close the dependent PRs at
/// merge time, before we've moved them off the merging branch.
///
/// The check is a plain string grep over every Rust source file in
/// the merge subsystem.
#[test]
fn inv1_no_delete_branch_flag_in_merge_module() {
    let merge_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/merge");
    let mut hits = Vec::new();
    for entry in walkdir(&merge_dir) {
        // Skip this test file — it has to reference the forbidden
        // string by definition.
        if entry.file_name().and_then(|s| s.to_str()) == Some("invariants.rs") {
            continue;
        }
        let body = std::fs::read_to_string(&entry).expect("read source");
        for (lineno, raw) in body.lines().enumerate() {
            // Strip any //-style comment so we only inspect code.
            let code = match raw.find("//") {
                Some(idx) => &raw[..idx],
                None => raw,
            };
            if code.contains("--delete-branch") || code.contains("\"delete-branch\"") {
                hits.push(format!("{}:{}: {}", entry.display(), lineno + 1, raw.trim()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "INV-1 violated — found `--delete-branch` references in merge module:\n{}",
        hits.join("\n")
    );
}

fn walkdir(p: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(read) = std::fs::read_dir(p) {
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walkdir(&path));
            } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out
}

/// INV-2: retarget calls precede the delete call.
///
/// Drives the happy-path orchestrator with mocks set up to report 2
/// dependent PRs (#101, #102). Asserts the recorded call sequence
/// matches the plan §2 Day 5 ordering — and crucially that both
/// retargets happen BEFORE the remote-branch delete.
#[tokio::test]
async fn inv2_retarget_precedes_delete() {
    let rec = CallRecorder::new();
    let gh = MockGh::new(rec.clone(), vec![101, 102]);
    let gs = MockGs::new(rec.clone());

    let request = MergeRequest {
        bottom_pr_number: 100,
        bottom_branch: "feature/a".into(),
        trunk: "main".into(),
        strategy: "squash".into(),
    };

    run_happy_path(&PathBuf::from("/tmp/fake"), &request, &gh, &gs)
        .await
        .expect("orchestrator ok");

    let calls = rec.snapshot();
    let expected = vec![
        MockCall::GhMerge { number: 100, strategy: "squash".into() },
        MockCall::GsRepoSync,
        MockCall::GhListDependents { base: "feature/a".into() },
        MockCall::GhRetargetPr { number: 101, new_base: "main".into() },
        MockCall::GhRetargetPr { number: 102, new_base: "main".into() },
        MockCall::GitDeleteRemoteBranch { branch: "feature/a".into() },
        MockCall::GsStackRestack,
        MockCall::GsStackSubmit,
    ];
    assert_eq!(calls, expected);

    // Spell out INV-2 explicitly so the test name's intent is
    // visible from the assertion message alone.
    let delete_pos = calls
        .iter()
        .position(|c| matches!(c, MockCall::GitDeleteRemoteBranch { .. }))
        .expect("delete must occur");
    for (i, c) in calls.iter().enumerate() {
        if matches!(c, MockCall::GhRetargetPr { .. }) {
            assert!(
                i < delete_pos,
                "INV-2 violated: retarget at {i} but delete at {delete_pos}"
            );
        }
    }
}

/// INV-3 (kill-restart recovery): a daemon that goes down with a
/// merge_op in flight, on restart, marks the op `failed` and records
/// a recovery audit entry. Plan §10 W10 calls this an integration
/// test; we exercise it via the journal-only path (the real M5 W16
/// kill-restart-with-signals lands when the daemon is wired to drive
/// merge_stack from IPC and we can SIGKILL a real process).
#[tokio::test]
async fn inv3_recovery_marks_open_ops_failed_at_restart() {
    use crate::journal::MergeOpRecord;
    let journal = Journal::in_memory().unwrap();
    let id = Journal::new_op_id();
    journal
        .record_op_start(&MergeOpRecord {
            id: id.clone(),
            repo_path: "/tmp/r".into(),
            repo_id: "repo-test".into(),
            trunk: "main".into(),
            strategy: "squash".into(),
            started_at: "2026-01-01T00:00:00Z".into(),
            finished_at: None,
            state: "running".into(),
            last_error: None,
            requested_cancel: false,
            branches_json: None,
            username: None,
            last_paused_seq: None,
        })
        .await
        .unwrap();
    assert_eq!(journal.open_ops().await.unwrap().len(), 1);

    let events = EventBus::default();
    let n = super::recover_in_flight(&journal, &events).await.unwrap();
    assert_eq!(n, 1);
    assert_eq!(journal.open_ops().await.unwrap().len(), 0);
}

/// INV-4 (single-active-lock): two simulated concurrent merges
/// against the same PR — the second observes the first's lock
/// label and refuses. Real-process two-daemon test from the plan
/// is M5 W16; this proves the lock module itself works.
#[tokio::test]
async fn inv4_lock_refuses_when_held() {
    let labels = MockLabelAdapter::new();
    super::lock::acquire(&labels, "owner/repo", 10, "alice")
        .await
        .unwrap();
    let res = super::lock::acquire(&labels, "owner/repo", 10, "bob").await;
    assert!(res.is_err());
}

/// INV-6 (CI gate): the M3 driver doesn't enforce a WAIT_READY step
/// today — those CI / review checks are FSM additions in M3 W8/W9.
/// We assert the future-proofing instead: if `pr_merge` returns an
/// error from the adapter, the driver records `failed` and bails.
#[tokio::test]
async fn inv6_failure_in_pr_merge_bails_and_records() {
    use crate::merge::adapter::{CallRecorder, MockGh, MockGs};
    use async_trait::async_trait;

    // A specialised mock that always errors on pr_merge.
    struct FailingGh;
    #[async_trait]
    impl crate::merge::GhAdapter for FailingGh {
        async fn pr_merge(
            &self,
            _: &std::path::Path,
            _: u32,
            _: &str,
        ) -> anyhow::Result<()> {
            Err(anyhow::anyhow!("CI red"))
        }
        async fn list_dependents(
            &self,
            _: &std::path::Path,
            _: &str,
        ) -> anyhow::Result<Vec<u32>> {
            Ok(vec![])
        }
        async fn retarget_pr(
            &self,
            _: &std::path::Path,
            _: u32,
            _: &str,
        ) -> anyhow::Result<()> {
            Ok(())
        }
        async fn delete_remote_branch(
            &self,
            _: &std::path::Path,
            _: &str,
        ) -> anyhow::Result<()> {
            Ok(())
        }
    }

    let _ = CallRecorder::new();
    let gs = MockGs::new(CallRecorder::new());
    let journal = Journal::in_memory().unwrap();
    let events = EventBus::default();
    let labels = MockLabelAdapter::new();
    let cancel = CancelToken::new();
    let req = StackMergeRequest {
        repo_path: "/tmp/r".into(),
        trunk: "main".into(),
        strategy: "squash".into(),
        username: "tester".into(),
        branches: vec![("feature/a".into(), 1)],
    };
    let res = merge_stack(&req, &journal, &events, &FailingGh, &gs, &labels, &cancel)
        .await
        .expect("contract: mid-stream failures surface as Outcome::Failed, not Err");
    match res {
        crate::merge::StackMergeOutcome::Failed { error, .. } => {
            assert!(error.contains("CI red"), "expected adapter error to surface, got {error}");
        }
        other => panic!("expected Failed outcome, got {other:?}"),
    }
    // Op is finalised as failed (no longer open).
    assert!(journal.open_ops().await.unwrap().is_empty());
    // suppress unused warning
    let _ = MockGh::new(CallRecorder::new(), vec![]);
}

/// INV-7 (gs stack restack precedes gs stack submit): in the
/// full-stack happy path the recorded call sequence has
/// GsStackRestack at a strictly earlier index than GsStackSubmit
/// for every branch step.
#[tokio::test]
async fn inv7_restack_precedes_submit() {
    let rec = CallRecorder::new();
    let gh = MockGh::new(rec.clone(), vec![]);
    let gs = MockGs::new(rec.clone());
    let labels = MockLabelAdapter::new();
    let journal = Journal::in_memory().unwrap();
    let events = EventBus::default();
    let cancel = CancelToken::new();
    let req = StackMergeRequest {
        repo_path: "/tmp/r".into(),
        trunk: "main".into(),
        strategy: "squash".into(),
        username: "tester".into(),
        branches: vec![
            ("feature/a".into(), 1),
            ("feature/b".into(), 2),
        ],
    };
    merge_stack(&req, &journal, &events, &gh, &gs, &labels, &cancel)
        .await
        .unwrap();
    let calls = rec.snapshot();
    let mut last_restack: Option<usize> = None;
    for (i, c) in calls.iter().enumerate() {
        match c {
            MockCall::GsStackRestack => last_restack = Some(i),
            MockCall::GsStackSubmit => {
                let r = last_restack.expect("submit before any restack");
                assert!(r < i, "restack at {r} must precede submit at {i}");
            }
            _ => {}
        }
    }
}

/// Sanity check: no dependents means no retarget calls, but every
/// other step still runs in order.
#[tokio::test]
async fn no_dependents_still_runs_full_sequence() {
    let rec = CallRecorder::new();
    let gh = MockGh::new(rec.clone(), vec![]);
    let gs = MockGs::new(rec.clone());

    let request = MergeRequest {
        bottom_pr_number: 7,
        bottom_branch: "feature/solo".into(),
        trunk: "main".into(),
        strategy: "merge".into(),
    };

    let report = run_happy_path(&PathBuf::from("/tmp/fake"), &request, &gh, &gs)
        .await
        .expect("orchestrator ok");
    assert!(report.retargeted_prs.is_empty());

    let calls = rec.snapshot();
    let expected = vec![
        MockCall::GhMerge { number: 7, strategy: "merge".into() },
        MockCall::GsRepoSync,
        MockCall::GhListDependents { base: "feature/solo".into() },
        MockCall::GitDeleteRemoteBranch { branch: "feature/solo".into() },
        MockCall::GsStackRestack,
        MockCall::GsStackSubmit,
    ];
    assert_eq!(calls, expected);
}
