#!/usr/bin/env bash
# Installs everything env.sh expects into $BOUNCE_ESP_HOME. Safe to rerun.
set -euo pipefail
. "$(dirname "$0")/env.sh"
ESPUP_VERSION=v0.19.0
ESPFLASH_VERSION=v4.7.0
LDPROXY_VERSION=0.3.5

mkdir -p "$CARGO_HOME/bin" "$ESP/dl"
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  curl -sSfLo "$ESP/dl/rustup-init" https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
  chmod +x "$ESP/dl/rustup-init"
  "$ESP/dl/rustup-init" -y --no-modify-path --default-toolchain none
fi

if [ ! -x "$CARGO_HOME/bin/espup" ] || ! espup --version | grep -q "${ESPUP_VERSION#v}"; then
  curl -sSfLo "$CARGO_HOME/bin/espup" "https://github.com/esp-rs/espup/releases/download/$ESPUP_VERSION/espup-x86_64-unknown-linux-gnu"
  chmod +x "$CARGO_HOME/bin/espup"
fi
# espup symlinks ~/.espup/esp-clang; give it a throwaway HOME so ~ stays clean.
mkdir -p "$ESP/home"
HOME="$ESP/home" espup install -t esp32s3 --std -f "$ESP/export-esp.sh"

[ -x "$CARGO_HOME/bin/ldproxy" ] || cargo +esp install ldproxy --version "$LDPROXY_VERSION" --locked

if [ ! -x "$CARGO_HOME/bin/espflash" ]; then
  curl -sSfLo "$ESP/dl/espflash.zip" "https://github.com/esp-rs/espflash/releases/download/$ESPFLASH_VERSION/espflash-x86_64-unknown-linux-gnu.zip"
  nix shell nixpkgs#unzip -c unzip -o -d "$CARGO_HOME/bin" "$ESP/dl/espflash.zip"
  chmod +x "$CARGO_HOME/bin/espflash"
fi
echo "setup complete; now: . provisioning/esp/env.sh"
