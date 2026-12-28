#!/usr/bin/env bash
set -euo pipefail

app=$1
features=$2

if [[ $app == new ]]; then
  cargo build --package cargohold-cli --locked
  tool=$PWD/target/debug/cargohold
  folder=$(mktemp -d)/new-app
  "$tool" new "$folder"
  cd "$folder"
  sed --in-place "s|^cargohold = { git = \"[^\"]*\"|&, rev = \"$CARGOHOLD_REV\"|" Cargo.toml
  cargo metadata --format-version 1 > metadata.json
  "$tool" panel
  docker build --build-arg "FEATURES=$features" --tag app .
else
  docker build --build-arg "FEATURES=$features" --file "examples/$app/Dockerfile" --tag app .
fi
docker image inspect app --format '{{.Size}}' | numfmt --to=si --format 'the image has %.1fB'

docker run --detach --name app --network host \
  --env DATABASE_URL \
  --env OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:9 \
  --env OTEL_METRIC_EXPORT_INTERVAL=500 \
  --env PAYLOAD_SECRET=secret \
  --env SENTRY_DSN=nowhere \
  app start --development
trap 'docker logs app' EXIT
timeout 60 bash -c 'until curl --silent --fail http://127.0.0.1:3000/api/users/init; do sleep 0.5; done'
sleep 2
docker stop app
test "$(docker wait app)" = 0

case ",$features," in
  *,otel,*) docker logs app 2>&1 | grep "OpenTelemetry metrics cannot be sent" ;;
  *) docker logs app 2>&1 | grep "built without the feature \`otel\`" ;;
esac
case ",$features," in
  *,sentry,*) docker logs app 2>&1 | grep "SENTRY_DSN is not valid" ;;
  *) docker logs app 2>&1 | grep "built without the feature \`sentry\`" ;;
esac
