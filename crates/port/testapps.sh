#!/usr/bin/env bash
set -euo pipefail
export NODE_ENV=development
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
  own+=(--app "templates/$folder=templates::$template::payload_config::config")
done

for folder in example booking store club settings samples; do
  (
    cd "$root/crates/port/$folder"
    [ -e node_modules ] || ln -s ../../../compat/.payload/test/node_modules node_modules
    "$port" . src/payload.config.ts --out "$apps/port_$folder" \
      --module "crate::apps::port_$folder" --data "$data/port-$folder"
  )
  mv "$data/port-$folder/src/payload.config.json" "$data/port-$folder.json"
  own+=(--app "port-$folder=port_$folder::payload_config::config")
done

mapfile -t configs < <(sed 's#^#test/#' "$root/crates/port/testapps.txt")
PAYLOAD_DATABASE=postgres "$port" test "${configs[@]}" --capture buildConfigWithDefaults \
  --out "$apps" --module crate::apps --data "$data" --list "${own[@]}"

cd "$root/crates/port/settings"
others=(API_KEYS=true AUTO_LOGIN=true CONNECTIONS=4 COOKIE_DOMAIN=example.com DATABASE_ADAPTER=sqlite
  DATABASE_FILE=file:./shop.db DEFAULT_TITLE=New DRAFTS=off NODE_ENV=production
  FRONTEND_URL=https://front.example.com MAIL_KEY=key ORIGINS=https://a.example.com,https://b.example.com
  PAYLOAD_SECRET=long-secret PREVIEW_SECRET=secret STRICT=1
  RESEND_API_KEY=re_123456 S3_BUCKET=media S3_PREFIX=shop S3_REGION=us-east-1 SERVER_URL=https://example.com SESSION=long SHOP_NAME='Corner shop'
  SUPPORT_EMAIL=help@example.com UPLOAD_MB=7 WITH_NOTES=1 WITH_PRICES=1 WITH_REPORTS=1)
rm -rf "$data-others"
env "${others[@]}" "$port" . src/payload.config.ts --out "$data-others/apps" \
  --module crate::apps::port_settings --data "$data-others/data"
diff -r "$data-others/apps" "$apps/port_settings"
mv "$data-others/data/src/payload.config.json" "$data-others/data/port-settings.json"

cd "$root"
cargo build --quiet -p cargohold-testapps
PAYLOAD_DATABASE=postgres crates/port/compare.py "$data" target/debug/cargohold-testapp
env "${others[@]}" crates/port/compare.py "$data-others/data" target/debug/cargohold-testapp

cargo build --quiet -p cargohold-cli
for folder in compat/.payload/templates/blank crates/port/club; do
  app=$(mktemp -d)/new-app
  target/debug/cargohold port "$folder" "$app" --checkout .
  CARGO_TARGET_DIR=$root/target cargo check --quiet --manifest-path "$app/Cargo.toml"
  rm -r "$(dirname "$app")"
done
