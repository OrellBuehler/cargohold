#!/usr/bin/env bash
set -euo pipefail

failed=0

while IFS= read -r line; do
  target=$(sed -E "s/.*uses:[[:space:]]*['\"]?([^'\"[:space:]]+).*/\1/" <<< "$line")
  if [[ $target != ./* && ! $target =~ @[0-9a-f]{40}$ && ! $target =~ ^docker://.*@sha256:[0-9a-f]{64}$ ]]; then
    echo "not pinned to a commit: $line"
    failed=1
  fi
done < <(git grep -nE '^[[:space:]]*(-[[:space:]]+)?uses:' -- .github)

while IFS= read -r line; do
  if [[ ! $line =~ @sha256:[0-9a-f]{64} ]]; then
    echo "not pinned to a digest: $line"
    failed=1
  fi
done < <(git grep -nE '^[[:space:]]*(-[[:space:]]+)?(image|container):[[:space:]]*[^[:space:]]' -- .github compat/services.yml)

for workflow in $(git ls-files '.github/workflows/*.yml' '.github/workflows/*.yaml'); do
  if ! grep -qE '^permissions:' "$workflow"; then
    echo "no permissions at the top: $workflow"
    failed=1
  fi
done

exit "$failed"
