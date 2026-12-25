#!/usr/bin/env bash
set -euo pipefail

rust=false
javascript=false
pass_lists=false
harness=false

if [[ -f Cargo.toml ]]; then
  rust=true
elif [[ -n $(git ls-files '*.rs' '*Cargo.toml') ]]; then
  echo "Rust files without a Cargo.toml at the top of the repository" >&2
  exit 1
fi

if [[ -n $(git ls-files '*package.json') ]]; then
  javascript=true
fi

if [[ -n $(git ls-files '*package-lock.json' '*npm-shrinkwrap.json' '*pnpm-lock.yaml' '*yarn.lock' '*bun.lockb') ]]; then
  echo "JavaScript packages are locked by bun.lock only" >&2
  exit 1
fi

if grep -qsvE '^(#|[[:space:]]*$)' compat/pass/*.txt; then
  pass_lists=true
fi

if [[ ${GITHUB_EVENT_NAME:-} == workflow_dispatch ]] ||
  [[ -n $(git diff --name-only HEAD^1 HEAD -- compat .github/actions .github/workflows ':!compat/pass') ]]; then
  harness=true
fi

echo "rust=$rust"
echo "javascript=$javascript"
echo "pass-lists=$pass_lists"
echo "harness=$harness"
