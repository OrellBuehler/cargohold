#!/usr/bin/env bash
set -euo pipefail

checkout=$(realpath "${PAYLOAD_CHECKOUT:-$(dirname "$0")/.payload}")
export NODE_OPTIONS="--no-deprecation"

if [[ ${2:-} == --markdown ]]; then
  exit 3
fi

if [[ ${2:-} == --cli ]]; then
  config=$checkout/test/$1/config.ts
  [[ -f $config ]] || config=$checkout/test/$1.ts
  export PAYLOAD_CONFIG_PATH=$config
  shift 3
  exec node --import tsx "$checkout/test/__helpers/shared/runPayloadCLI.ts" "$@"
fi

cd "$checkout"
exec node --import tsx test/__cargohold/loopback.ts "$@"
