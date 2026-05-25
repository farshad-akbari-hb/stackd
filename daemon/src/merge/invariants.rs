//! Invariant tests for the merge driver.
//!
//! Mirrors DESIGN.md §12. Today covers INV-1 and INV-2; the FSM and
//! lock-related invariants (INV-3 onwards) get tests when their
//! subsystems land in M3.
//!
//! Builds with `cargo test -p stackd-daemon`; no special features.

#![cfg(test)]

use std::path::PathBuf;

use super::{run_happy_path, CallRecorder, MergeRequest, MockCall, MockGh, MockGs};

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
