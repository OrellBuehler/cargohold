#!/usr/bin/env bash
set -euo pipefail

rust=false
javascript=false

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

echo "rust=$rust"
echo "javascript=$javascript"
