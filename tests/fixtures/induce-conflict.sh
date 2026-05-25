#!/usr/bin/env bash
#
# Induces a real git-spice restack conflict on top of the
# three-branch-stack fixture, then leaves the repo in the conflicted
# state for the M0 Day 4 spike to operate on.
#
# Layout after the script:
#   <out>/three-branch-stack/   <-- extracted fixture, mid-restack
#                                   .git/rebase-merge/ exists, the
#                                   conflicted file is in stage 1/2/3
#                                   form.
#
# Strategy: introduce a divergent edit on feature/b's `shared.txt`
# after feature/c was tracked. Then `gs branch restack feature/c`
# tries to replay feature/c's commit (which also edits shared.txt) on
# top of the new feature/b — collision on the same line → conflict.
#
# Idempotent: wipes <out>/three-branch-stack before extracting.

set -euo pipefail

GS="$(command -v git-spice || true)"
if [ -z "${GS}" ]; then
    echo "ERROR: git-spice not on PATH" >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARBALL="${SCRIPT_DIR}/repos/three-branch-stack.tar.gz"
OUT_DIR="${1:-${SCRIPT_DIR}/tmp/induced-conflict}"

if [ ! -f "${TARBALL}" ]; then
    echo "ERROR: fixture tarball missing at ${TARBALL}" >&2
    echo "Run tests/fixtures/make-fixture-repo.sh first." >&2
    exit 1
fi

mkdir -p "${OUT_DIR}"
rm -rf "${OUT_DIR}/three-branch-stack"

tar -xzf "${TARBALL}" -C "${OUT_DIR}"
REPO="${OUT_DIR}/three-branch-stack"
cd "${REPO}"

# Step 1. Add c.txt-touching content to feature/c so the restack has
# something to actually re-apply with conflict.
"${GS}" branch checkout feature/c >/dev/null

cat > shared.txt <<'EOF'
line 1
line 2 from feature/c
line 3
EOF
git add shared.txt
git -c commit.gpgsign=false commit -q -m "feature/c: rewrite line 2"

# Step 2. Add a divergent edit on feature/b that the restack must
# replay over.
"${GS}" branch checkout feature/b >/dev/null

cat > shared.txt <<'EOF'
line 1
line 2 from feature/b
line 3
EOF
git add shared.txt
git -c commit.gpgsign=false commit -q -m "feature/b: rewrite line 2"

# Step 3. Restack feature/c. This must conflict on shared.txt.
"${GS}" branch checkout feature/c >/dev/null
if "${GS}" branch restack 2>&1; then
    echo "ERROR: expected restack to conflict but it succeeded" >&2
    exit 1
fi

# At this point .git/rebase-merge/ exists and shared.txt has conflict markers.
if [ ! -d ".git/rebase-merge" ]; then
    echo "ERROR: .git/rebase-merge/ not present after restack" >&2
    exit 1
fi

cat <<EOF
---
Conflict induced at: ${REPO}
On branch: $(git symbolic-ref --short HEAD 2>/dev/null || cat .git/rebase-merge/head-name 2>/dev/null || echo '(detached)')
Conflicted file(s):
$(git -c color.ui=never diff --name-only --diff-filter=U)

stage 1 (BASE):
$(git show :1:shared.txt 2>/dev/null | sed 's/^/  /')
stage 2 (OURS / feature/b head):
$(git show :2:shared.txt 2>/dev/null | sed 's/^/  /')
stage 3 (THEIRS / feature/c commit being applied):
$(git show :3:shared.txt 2>/dev/null | sed 's/^/  /')

Continue with:
  STACKD_REPO=${REPO} cargo run -p stackd-daemon
EOF
