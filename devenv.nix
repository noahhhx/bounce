{ pkgs, lib, config, ... }:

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
  ];

  # https://devenv.sh/languages/rust/
  languages.rust = {
    enable = true;
    channel = "stable";
    components = [
      "rustc"
      "cargo"
      "clippy"
      "rustfmt"
      "rust-analyzer"
    ];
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
