#!/usr/bin/env bash
set -euo pipefail

checkout=$PWD
app=$(mktemp -d)/my-app
psql "$DATABASE_URL" --quiet --command "drop database if exists my_app" --command "create database my_app"
export DATABASE_URL=${DATABASE_URL%/*}/my_app
export CARGO_TARGET_DIR=$checkout/target
cargo build --package cargohold-cli --locked
PATH=$CARGO_TARGET_DIR/debug:$PATH
cargohold new "$app" --checkout "$checkout"

cd "$app"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
python3 -B .github/scripts/dependencies.py
cargohold help --json | jq --exit-status '.result.commands | map(.name) | contains(["start", "migrate:create", "generate:rust-types"])'
cargohold info --json | jq --exit-status '.result.binaries.rustc and any(.result.packages[]; .name == "cargohold")'
cargohold generate:types
grep --quiet "export interface User" payload-types.ts
cargohold generate:graphQLSchema
grep --quiet "type User " schema.graphql
cargohold generate:rust-types
sed --in-place "s/^mod config;/&\nmod generated_types;/" src/main.rs
cargo fmt --check

cargohold migrate:create first
cargohold migrate
cargohold migrate:status --json | jq --exit-status '.result | length == 1 and .[0].ran'
cargohold createDocuments --slug tags --documents '[{"data":{"name":"news"}}]'
cargohold findDocuments --slug tags --json | jq --exit-status '.result.docs[0].name == "news"'

"$CARGO_TARGET_DIR/debug/my-app" start --port 0 2> start.log &
timeout 20 bash -c 'until grep --quiet Listening start.log; do sleep 0.1; done'
curl --silent --fail "http://127.0.0.1:$(sed --quiet 's/^Listening.*://p' start.log)/api/users/init"
kill -TERM $!
wait $!
