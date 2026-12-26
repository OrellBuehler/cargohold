#!/usr/bin/env bash
set -euo pipefail

failed=0

for manifest in $(git ls-files 'package.json' '*/package.json'); do
  folder=$(dirname "$manifest")
  while [[ ! -f $folder/bun.lock && $folder != . ]]; do
    folder=$(dirname "$folder")
  done
  if [[ ! -f $folder/bun.lock ]]; then
    echo "$manifest has no bun.lock beside or above it"
    failed=1
  fi
done

for lock in $(git ls-files 'bun.lock' '*/bun.lock'); do
  folder=$(dirname "$lock")
  echo "== $folder"
  if ! (
    cd "$folder"
    bun -e '
      const { install = {} } = Bun.TOML.parse(await Bun.file("bunfig.toml").text())
      const wrong = []
      if (install.ignoreScripts !== true) wrong.push("ignoreScripts = true")
      if (install.exact !== true) wrong.push("exact = true")
      if (!(install.minimumReleaseAge >= 604800)) wrong.push("minimumReleaseAge = 604800")
      if (wrong.length) {
        console.error(`bunfig.toml needs [install] ${wrong.join(", ")}`)
        process.exit(1)
      }
    ' &&
    bun install --frozen-lockfile --ignore-scripts &&
    bun audit &&
    bun run --if-present check &&
    bun run --if-present test &&
    if [[ $folder != examples/*/web ]]; then bun run --if-present build; fi
  ); then
    failed=1
  fi
done

exit "$failed"
