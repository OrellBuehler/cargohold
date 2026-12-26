#!/usr/bin/env bash
set -euo pipefail

name=mongodb
version=3.11.0
checksum=60938225c35a391e1664afbfcfcf597959a6b0deaf55e9c7a32cd10944b21ec1

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl -sSfL --retry 3 "https://static.crates.io/crates/$name/$name-$version.crate" -o "$work/release"
echo "$checksum  $work/release" | sha256sum --check --quiet
tar xzf "$work/release" -C "$work"
patch --silent --strip 1 --directory "$work/$name-$version" < "vendor/$name.patch"

changed=$(diff -rq "$work/$name-$version" "vendor/$name" | grep -v "^Only in $work/" | grep -vxE "Only in vendor/$name: (CHANGES.md|LICENSE)" || true)
if [[ -n $changed ]]; then
  echo "vendor/$name differs from release $version with vendor/$name.patch:"
  echo "$changed"
  exit 1
fi
