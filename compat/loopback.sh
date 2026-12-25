#!/usr/bin/env bash
set -euo pipefail

cd "${PAYLOAD_CHECKOUT:-$(dirname "$0")/.payload}"
export NODE_OPTIONS="--no-deprecation"
exec node --import tsx test/__cargohold/loopback.ts "$@"
