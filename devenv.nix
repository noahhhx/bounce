{ pkgs, lib, config, ... }:

let
  pi = pkgs.pkgsCross.aarch64-multiplatform;
in
{
  # https://devenv.sh/packages/
  packages = [
    pkgs.git
    pkgs.curl
    pkgs.jq
    pkgs.pkg-config
    pkgs.alsa-lib
    # provisioning/pi: patch and validate Raspberry Pi OS images
    pkgs.mtools
    pkgs.yq-go
    pkgs.cloud-init
    pkgs.netplan
    # web: build the Leptos UI to wasm. wasm-bindgen-cli must match the
    # wasm-bindgen version pinned in web/Cargo.toml.
    pkgs.trunk
    pkgs.wasm-bindgen-cli
    pkgs.binaryen
  ];

  # https://devenv.sh/languages/rust/
  languages.rust = {
    enable = true;
    channel = "stable";
    targets = [ "aarch64-unknown-linux-gnu" "wasm32-unknown-unknown" ];
    components = [
      "rustc"
      "cargo"
      "clippy"
      "rustfmt"
      "rust-analyzer"
    ];
  };

  env = {
    PKG_CONFIG_ALLOW_CROSS = "1";
    PKG_CONFIG_PATH_aarch64_unknown_linux_gnu = "${pi.alsa-lib.dev}/lib/pkgconfig";
  };

  # https://devenv.sh/languages/python/
  languages.python = {
    enable = true;
    venv = {
      enable = true;
      requirements = builtins.readFile ./docs/requirements.txt;
    };
  };

  # https://devenv.sh/scripts/
  scripts.hello.exec = "echo hello from devenv";
  scripts.aarch64-cc.exec = ''
    exec env -u NIX_LDFLAGS NIX_DONT_SET_RPATH_aarch64_unknown_linux_gnu=1 \
      ${pi.stdenv.cc}/bin/aarch64-unknown-linux-gnu-gcc "$@"
  '';

  # https://devenv.sh/git-hooks/
  git-hooks.hooks = {
    rustfmt = {
      enable = true;
      entry = "cargo fmt --all -- --check";
      pass_filenames = false;
      files = "\\.rs$";
      language = "system";
    };
    clippy = {
      enable = true;
      entry = "cargo clippy --all-targets --all-features -- -D warnings -W clippy::pedantic";
      pass_filenames = false;
      files = "\\.rs$";
      language = "system";
    };
  };

  # https://devenv.sh/tests/
  enterTest = ''
    cargo clippy --version
    cargo fmt --version
  '';
}
