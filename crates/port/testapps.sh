#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
data=$root/target/port
apps=$root/crates/testapps/src/apps
port=$root/target/debug/cargohold-port
templates=(blank ecommerce website)
rm -rf "$data"
cd "$root"
cargo build --quiet -p cargohold-port

cd "$root/compat/.payload"
own=(--app collections-rest=collections_rest::config)
for template in "${templates[@]}"; do
  (
    cd "templates/$template"
    "$port" . src/payload.config.ts --out "$apps/templates/$template" \
      --module "crate::apps::templates::$template" --data "$data/templates/$template"
  )
  mv "$data/templates/$template/src/payload.config.json" "$data/templates/$template.json"
  own+=(--app "templates/$template=templates::$template::src::payload_config::config")
done

mapfile -t configs < <(sed 's#^#test/#' "$root/crates/port/testapps.txt")
PAYLOAD_DATABASE=postgres "$port" test "${configs[@]}" --capture buildConfigWithDefaults \
  --out "$apps" --module crate::apps --data "$data" --list "${own[@]}"

cd "$root"
cargo build --quiet -p cargohold-testapps
crates/port/compare.py "$data" target/debug/cargohold-testapp
