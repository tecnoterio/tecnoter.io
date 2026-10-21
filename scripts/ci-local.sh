#!/usr/bin/env bash
# Run what .github/workflows/zola.yml runs, on this machine, before pushing.
#
# CI starts from a clean checkout, so this does too: HEAD is checked out into a
# temporary worktree and both jobs run there. A test that passes in the working
# copy only because an earlier build left public/ or static/*.json behind fails
# here, as it would in CI. Uncommitted changes are therefore not tested.
#
# The browser halves skip when no browser is found, which is right for
# `make test` and wrong here: CI always has one, so a skip would be a pass CI
# does not give. Missing tools fail instead.
#
#   PR=42   build with the preview base path, as a pull request run does
set -euo pipefail

repo=$(git rev-parse --show-toplevel)
cd "$repo"

need() { command -v "$1" >/dev/null 2>&1 || { echo "test-ci: $1 not found ($2)" >&2; exit 1; }; }
need cargo      "rustup"
need wasm-pack  "cargo install wasm-pack"
need wasm-opt   "binaryen; CI installs it, and the size budget depends on it"
need zola       "https://www.getzola.org"
need python3    ""
need node       "22, as in CI"

CHROME=${CHROME:-$(command -v chromium chromium-browser google-chrome google-chrome-stable 2>/dev/null | head -1 || true)}
CHROMEDRIVER=${CHROMEDRIVER:-$(command -v chromedriver 2>/dev/null || true)}
[ -n "$CHROME" ] || { echo "test-ci: no chrome; set CHROME=" >&2; exit 1; }
[ -n "$CHROMEDRIVER" ] || { echo "test-ci: no chromedriver; set CHROMEDRIVER=" >&2; exit 1; }

if [ -n "$(git status --porcelain)" ]; then
  echo "test-ci: uncommitted changes are not tested; CI sees HEAD ($(git rev-parse --short HEAD))"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/tecnoter-ci.XXXXXX")
trap 'git -C "$repo" worktree remove --force "$work" >/dev/null 2>&1 || rm -rf "$work"' EXIT
git worktree add --quiet --detach "$work" HEAD

# A fresh checkout would recompile everything; reusing a target directory kept
# for this purpose keeps the run short without sharing the working copy's.
export CARGO_TARGET_DIR="$repo/target/ci"
export CHROME CHROMEDRIVER
cd "$work"

echo "== job: test"
make test

echo "== job: build"
base=""
[ -n "${PR:-}" ] && base="/$(basename "$repo")/pr-$PR"
# A fresh build, not the one the test job left: the steps below are the
# workflow's, not `make build`, so a drift between the two shows up here.
rm -rf public static/js/wasm
make build-wasm
python3 scripts/zola/build-index-json.py .
TECNOTER_BASE="$base" zola build
python3 scripts/zola/check-parity.py .
make size-budget

echo "test-ci: both jobs passed on $(git rev-parse --short HEAD)"
