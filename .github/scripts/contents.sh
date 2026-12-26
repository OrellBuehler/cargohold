#!/usr/bin/env bash
set -euo pipefail

if [[ -n $(git ls-files '*package-lock.json' '*npm-shrinkwrap.json' '*pnpm-lock.yaml' '*yarn.lock' '*bun.lockb') ]]; then
  echo "JavaScript packages are locked by bun.lock only" >&2
  exit 1
fi
