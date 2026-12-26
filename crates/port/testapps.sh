#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
data=$root/target/port
apps=$root/crates/testapps/src/apps
port=$root/target/debug/cargohold-port
templates=(blank ecommerce website with-postgres)
rm -rf "$data"
cd "$root"
cargo build --quiet -p cargohold-port
if [ ! -e crates/port/samples/node_modules ]; then
  packages=$root/compat/.payload
  mkdir crates/port/samples/node_modules
  ln -s "$packages"/test/node_modules/* \
    "$packages"/node_modules/.bun/node_modules/{date-fns,lodash} crates/port/samples/node_modules
fi
bun build --target=node crates/port/samples/record.ts | node --input-type=module -

cd "$root/compat/.payload"
own=(--app collections-rest=collections_rest::config)
for folder in "${templates[@]}"; do
  template=${folder//-/_}
  (
    cd "templates/$folder"
    [ -e node_modules ] || ln -s ../../test/node_modules node_modules
    "$port" . src/payload.config.ts --out "$apps/templates/$template" \
      --module "crate::apps::templates::$template" --data "$data/templates/$template" \
      --panel "$root/packages/panel"
  )
  mv "$data/templates/$template/src/payload.config.json" "$data/templates/$folder.json"
  own+=(--app "templates/$folder=templates::$template::src::payload_config::config")
done

for folder in example booking store samples; do
  (
    cd "$root/crates/port/$folder"
    [ -e node_modules ] || ln -s ../../../compat/.payload/test/node_modules node_modules
    "$port" . src/payload.config.ts --out "$apps/port_$folder" \
      --module "crate::apps::port_$folder" --data "$data/port-$folder"
  )
  mv "$data/port-$folder/src/payload.config.json" "$data/port-$folder.json"
  own+=(--app "port-$folder=port_$folder::src::payload_config::config")
done

mapfile -t configs < <(sed 's#^#test/#' "$root/crates/port/testapps.txt")
PAYLOAD_DATABASE=postgres "$port" test "${configs[@]}" --capture buildConfigWithDefaults \
  --out "$apps" --module crate::apps --data "$data" --list "${own[@]}"

cd "$root"
cargo build --quiet -p cargohold-testapps
crates/port/compare.py "$data" target/debug/cargohold-testapp
