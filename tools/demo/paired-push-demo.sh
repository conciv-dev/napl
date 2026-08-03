#!/usr/bin/env bash
set -euo pipefail

work="$(mktemp -d "${TMPDIR:-/tmp}/paired-push-demo.XXXXXX")"
trap 'rm -rf "$work"' EXIT

remote="$work/remote.git"
clone="$work/clone"

git init -q --bare "$remote"
git init -q "$clone"

cd "$clone"
git config user.email demo@example.com
git config user.name "Paired Push Demo"
git config commit.gpgsign false
git remote add origin "$remote"

printf 'work\n' > file.txt
git add file.txt
git commit -q -m "user work on the branch"
git branch -M main

git checkout -q --orphan napl-store
git rm -qrf .
printf 'store object\n' > object.txt
git add object.txt
git commit -q -m "napl-store: store objects"
git checkout -q main

echo "=============================================================="
echo "PHASE A: only the store refspec is configured"
echo "=============================================================="
git config --unset-all remote.origin.push || true
git config --add remote.origin.push 'refs/heads/napl-store:refs/heads/napl-store'
echo "remote.origin.push ="
git config --get-all remote.origin.push | sed 's/^/    /'
echo
echo "local refs:"
git for-each-ref --format='    %(refname:short) %(objectname:short)' refs/heads
echo
echo "running: git push"
git push 2>&1 | sed 's/^/    /'
echo
echo "refs that actually arrived on the remote:"
git --git-dir="$remote" for-each-ref --format='    %(refname:short) %(objectname:short)' refs/heads
echo
if git --git-dir="$remote" show-ref -q --verify refs/heads/main; then
  echo "PHASE A SUMMARY: main reached the remote (no footgun)."
else
  echo "PHASE A SUMMARY: napl-store reached the remote but main did NOT."
  echo "  The user typed 'git push', git reported success, and the branch"
  echo "  they were working on was silently left behind. This is the footgun."
fi
echo

echo "=============================================================="
echo "PHASE B: the branch refspec is added alongside it"
echo "=============================================================="
git config --add remote.origin.push 'refs/heads/*:refs/heads/*'
echo "remote.origin.push ="
git config --get-all remote.origin.push | sed 's/^/    /'
echo
echo "running: git push"
git push 2>&1 | sed 's/^/    /'
echo
echo "refs that actually arrived on the remote:"
git --git-dir="$remote" for-each-ref --format='    %(refname:short) %(objectname:short)' refs/heads
echo
if git --git-dir="$remote" show-ref -q --verify refs/heads/main &&
   git --git-dir="$remote" show-ref -q --verify refs/heads/napl-store; then
  echo "PHASE B SUMMARY: both main and napl-store reached the remote."
  echo "  A bare 'git push' now carries the branch and the store together,"
  echo "  but only because this exact two-line config is installed."
else
  echo "PHASE B SUMMARY: expected both refs on the remote, but they are not both there."
  exit 1
fi
