#!/usr/bin/env bash
set -euo pipefail
export NODE_ENV=development PAYLOAD_TELEMETRY_DISABLED=1 TZ=UTC
export CRON_SECRET=cron OAUTH_CLIENT_ID=club PAYLOAD_SECRET=TEST_SECRET SERVER_URL=http://club.test SITE_URL=http://site.test
export AZURE_URL=http://127.0.0.1:10000/store EMAIL_FROM=shop@example.com GCS_BUCKET=store GCS_PROJECT=store RATES_URL=http://localhost:4103
export AZURE_CONNECTION="DefaultEndpointsProtocol=http;AccountName=store;AccountKey=c3RvcmU=;BlobEndpoint=$AZURE_URL;"
app=${1:?"Usage: check.sh <booking|club|store> [<address of the Postgres server for club>]"}
root=$(cd "$(dirname "$0")/../.." && pwd)
original=$root/crates/port/$app
folder=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$folder"; docker rm --force mongodb-4104 > /dev/null 2>&1' EXIT
cd "$root"
case $app in
  club)
    for name in payload cargohold; do
      psql --quiet "$2/postgres" -c "drop database if exists club_$name" -c "create database club_$name"
    done
    database=$2/club_NAME
    ;;
  store)
    .github/scripts/mongodb.sh 4104 > /dev/null
    database=mongodb://127.0.0.1:4104/?directConnection=true
    ;;
  *) database=file:$folder/NAME.db ;;
esac
[ -e "$original/node_modules" ] || ln -s ../../../compat/.payload/test/node_modules "$original/node_modules"
cargo build --quiet -p cargohold-cli
target/debug/cargohold port "$original" "$folder/$app" --checkout . > /dev/null
CARGO_TARGET_DIR=$root/target cargo build --quiet --manifest-path "$folder/$app/Cargo.toml"
loader=$root/compat/.payload/node_modules/tsx/dist/loader.mjs
DATABASE_URL=${database/NAME/payload} DATABASE_NAME=payload PHOTOS_DIR=$folder/payload \
  node --import "$loader" crates/port/check/serve.mjs "$original" 4101 > "$folder/payload.log" 2>&1 &
DATABASE_URL=${database/NAME/cargohold} DATABASE_NAME=cargohold PHOTOS_DIR=$folder/cargohold PORT=4102 \
  "target/debug/$app" start --development > "$folder/cargohold.log" 2>&1 &
for port in 4101 4102; do
  curl --silent --output /dev/null --retry 60 --retry-delay 1 --retry-connrefused "localhost:$port/api/users" ||
    { tail -n 20 "$folder"/*.log; exit 1; }
done
bun "$original/check.ts" \
  "http://localhost:4101,${database/NAME/payload},$folder/payload.log" \
  "http://localhost:4102,${database/NAME/cargohold},$folder/cargohold.log" || {
  [ -z "${KEEP:-}" ] || cp "$folder"/*.log "$KEEP"
  exit 1
}
