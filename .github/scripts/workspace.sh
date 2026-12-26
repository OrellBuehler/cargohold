#!/usr/bin/env bash
set -euo pipefail

members=$(cargo metadata --format-version 1 --no-deps --locked | jq -r --arg root "$PWD/" '.packages[].manifest_path | ltrimstr($root)')
outside=$(comm -23 <(git ls-files 'Cargo.toml' '*/Cargo.toml' ':!vendor' | sort) <(printf 'Cargo.toml\n%s\n' "$members" | sort -u))

if [[ -n $outside ]]; then
  echo "not in the workspace, so no check would see them:"
  echo "$outside"
  exit 1
fi
