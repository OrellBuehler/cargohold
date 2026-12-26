#!/usr/bin/env bash
set -euo pipefail
export NODE_ENV=development PAYLOAD_TELEMETRY_DISABLED=1 TZ=UTC
export CRON_SECRET=cron OAUTH_CLIENT_ID=club PAYLOAD_SECRET=TEST_SECRET SERVER_URL=http://club.test SITE_URL=http://site.test
root=$(cd "$(dirname "$0")/../.." && pwd)
club=$root/crates/port/club
server=${1:?"Usage: club.sh postgres://user:password@host:port"}
folder=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$folder"' EXIT
cd "$root"
[ -e "$club/node_modules" ] || ln -s ../../../compat/.payload/test/node_modules "$club/node_modules"
cargo build --quiet -p cargohold-cli
target/debug/cargohold port "$club" "$folder/club" --checkout . > /dev/null
CARGO_TARGET_DIR=$root/target cargo build --quiet --manifest-path "$folder/club/Cargo.toml"
for name in payload cargohold; do
  psql --quiet "$server/postgres" -c "drop database if exists club_$name" -c "create database club_$name"
done
loader=$root/compat/.payload/node_modules/tsx/dist/loader.mjs
DATABASE_URL=$server/club_payload node --import "$loader" "$club/check/serve.mjs" "$club" 4101 > "$folder/payload.log" 2>&1 &
DATABASE_URL=$server/club_cargohold PORT=4102 target/debug/club start --development > "$folder/cargohold.log" 2>&1 &
for port in 4101 4102; do
  curl --silent --output /dev/null --retry 60 --retry-delay 1 --retry-connrefused "localhost:$port/api/users"
done
bun "$club/check/compare.ts" \
  "http://localhost:4101,$server/club_payload,$folder/payload.log" \
  "http://localhost:4102,$server/club_cargohold,$folder/cargohold.log"
