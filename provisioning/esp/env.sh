# Source from bash or zsh:  . provisioning/esp/env.sh
# Everything lives under $BOUNCE_ESP_HOME (default ~/.cache/bounce/esp).
export ESP="${BOUNCE_ESP_HOME:-$HOME/.cache/bounce/esp}"

export RUSTUP_HOME="$ESP/rustup"
export CARGO_HOME="$ESP/cargo"
export CARGO_INSTALL_ROOT="$CARGO_HOME"
export ESP_IDF_TOOLS_INSTALL_DIR="custom:$ESP/espressif"
export ESPUP_EXPORT_FILE="$ESP/export-esp.sh"
export PIP_CACHE_DIR="$ESP/cache/pip"
export IDF_COMPONENT_CACHE_PATH="$ESP/cache/idf-components"

# A devenv/nix-shell rust setup leaks these; they point at a different toolchain.
unset RUST_SRC_PATH RUSTUP_TOOLCHAIN RUSTC CARGO_BUILD_TARGET IDF_PATH IDF_TOOLS_PATH IDF_PYTHON_ENV_PATH
unset CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER

# Host tools from nixpkgs: cc for build scripts, python3+git for the ESP-IDF installer.
for _p in gcc python3 git; do
  _out="$(nix build --no-link --print-out-paths "nixpkgs#$_p^out" 2>/dev/null)"
  [ -n "$_out" ] && PATH="$_out/bin:$PATH"
done
unset _p _out
# bindgen's build script is linked by nix gcc, so it dlopens esp-clang's libclang
# through the normal loader, not nix-ld; libclang needs libstdc++.
_cclib="$(nix build --no-link --print-out-paths "nixpkgs#stdenv.cc.cc^lib" 2>/dev/null)"
export LD_LIBRARY_PATH="$_cclib/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
unset _cclib

export PATH="$CARGO_HOME/bin:$PATH"
[ -f "$ESP/export-esp.sh" ] && . "$ESP/export-esp.sh"
: "${NIX_LD:?nix-ld is required (programs.nix-ld.enable = true)}"
