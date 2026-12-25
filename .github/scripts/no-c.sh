#!/usr/bin/env bash
set -euo pipefail

export CC=/bin/false CXX=/bin/false AR=/bin/false HOST_CC=/bin/false HOST_CXX=/bin/false CMAKE=/bin/false PKG_CONFIG=/bin/false

cargo build --workspace --all-features --locked --message-format=json-render-diagnostics > "${RUNNER_TEMP:-/tmp}/build.json"

failed=0
while IFS= read -r program; do
  while IFS= read -r library; do
    case $library in
      libc.so.6 | libm.so.6 | libgcc_s.so.1 | ld-linux*.so.*) ;;
      *)
        echo "$program links $library"
        failed=1
        ;;
    esac
  done < <(readelf -d "$program" | sed -nE 's/.*\(NEEDED\).*\[(.*)\]/\1/p')
done < <(jq -r 'select(.reason == "compiler-artifact") | .executable // empty' "${RUNNER_TEMP:-/tmp}/build.json")

exit "$failed"
