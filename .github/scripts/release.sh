#!/usr/bin/env bash
set -euo pipefail

root=$PWD
release=$root/release
mkdir -p "$release"

pack() {
  tar -czf "$release/$1.tar.gz" -C "$2" .
}

case $1 in
  panel)
    pack cargohold-panel "$2"
    ;;
  tool)
    target=$2
    work=$(mktemp -d)
    mkdir "$work/panel" "$work/files"
    tar -xzf "$release/cargohold-panel.tar.gz" -C "$work/panel"
    CARGOHOLD_PANEL_DIR=$work/panel cargo build --release --locked --target "$target" -p cargohold-cli
    cp "target/$target/release/cargohold" LICENSE "$release/THIRD-PARTY-LICENSES.txt" "$work/files"
    pack "cargohold-$target" "$work/files"

    "$work/files/cargohold" new "$work/my-app"
    cd "$work/my-app"
    "$work/files/cargohold" panel
    diff -r "$work/panel" target/cargohold-panel/dist
    ;;
esac
