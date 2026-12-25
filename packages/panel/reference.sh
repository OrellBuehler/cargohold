#!/usr/bin/env bash
set -euo pipefail

panel=$(cd "$(dirname "$0")" && pwd)
checkout=${PAYLOAD_CHECKOUT:-$panel/../../compat/.payload}
port=${PORT:-3000}
work=${PANEL_WORK:-$(mktemp -d)}

rm -rf "$checkout/test/__panel-$port"
cp -r "$panel/reference" "$checkout/test/__panel-$port"
cd "$checkout"

export NODE_OPTIONS="--no-deprecation --max-old-space-size=8192"
export TSX_TSCONFIG_PATH="test/__panel-$port/tsconfig.json"
exec node --import tsx --import "./test/__panel-$port/hooks.mjs" "test/__panel-$port/server.ts" \
  "$@" --port "$port" --work "$work" --build "$panel/build.ts"
