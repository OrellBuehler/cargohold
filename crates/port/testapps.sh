#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
data=$root/target/port
rm -rf "$data"
cd "$root"
cargo build --quiet -p cargohold-port
cd compat/.payload
mapfile -t configs < <(sed 's#^#test/#' "$root/crates/port/testapps.txt")
PAYLOAD_DATABASE=postgres "$root/target/debug/cargohold-port" test "${configs[@]}" \
  --capture buildConfigWithDefaults \
  --out "$root/crates/testapps/src/apps" --module crate::apps \
  --data "$data" --list --app collections-rest=collections_rest::config
cd "$root"
cargo build --quiet -p cargohold-testapps
crates/port/compare.py "$data" target/debug/cargohold-testapp
