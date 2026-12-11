{ pkgs, lib, config, ... }:

let
  pi = pkgs.pkgsCross.aarch64-multiplatform;

  # PipeWire client config for Soloist. Soloist skips PipeWire, and with it
  # --audio-device, unless it finds client.conf, which NixOS keeps in the
  # store rather than /usr/share. The rule pins Soloist's stream at unity
  # gain: bounce applies the Spotify volume itself, as Soloist would otherwise do.
  soloistPipewireConf = pkgs.linkFarm "soloist-pipewire-conf" {
    "client.conf" = "${pkgs.pipewire}/share/pipewire/client.conf";
    "client.conf.d/50-bounce-unity.conf" = pkgs.writeText "50-bounce-unity.conf" ''
      stream.rules = [
        {
          matches = [ { application.name = "Spotify" } ]
          actions = {
            update-props = {
              channelmix.min-volume = 1.0
              channelmix.max-volume = 1.0
            }
          }
        }
      ]
    '';
  };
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
    # soloist-*: pw-cli makes the capture sink, pw-record reads it
    pkgs.pipewire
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

  # Spotify Soloist, the binary behind the spotify source. Spotify
  # forbids redistributing the binary and expires each build after 90
  # days, so soloist-fetch downloads the current build into the devenv
  # state dir instead of pinning it in Nix. Run it again to update.
  scripts.soloist-fetch.exec = ''
    set -euo pipefail
    dir="$DEVENV_STATE/soloist"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    curl --fail --location -o "$tmp/soloist.tar.gz" \
      https://soloist-builds.spotifycdn.com/soloist_release_x86_64.tar.gz
    tar -xzf "$tmp/soloist.tar.gz" -C "$tmp" soloist
    chmod u+w "$tmp/soloist"
    ${pkgs.patchelf}/bin/patchelf \
      --set-interpreter ${pkgs.glibc}/lib/ld-linux-x86-64.so.2 \
      --set-rpath ${lib.makeLibraryPath [ pkgs.stdenv.cc.cc.lib pkgs.pipewire pkgs.libpulseaudio ]} \
      "$tmp/soloist"
    mkdir -p "$dir"
    mv "$tmp/soloist" "$dir/soloist"
    "$dir/soloist" --version
  '';
  # Every soloist-* run shares one data dir, so the API key from
  # `soloist setup-api-key` and the paired session survive restarts.
  scripts.soloist.exec = ''
    export PIPEWIRE_CONFIG_DIR=${soloistPipewireConf}
    dir="$DEVENV_STATE/soloist"
    if [ ! -x "$dir/soloist" ]; then
      echo "soloist is not downloaded yet: run soloist-fetch" >&2
      exit 1
    fi
    case "''${1:-}" in
      setup-api-key|ctl) exec "$dir/soloist" "$@" -D "$dir/data" ;;
    esac
    exec "$dir/soloist" -D "$dir/data" -C "$dir/cache" "$@"
  '';
  # A PipeWire sink nothing listens to, for Soloist to play into and
  # bounce to capture from. It lingers until PipeWire restarts.
  scripts.soloist-sink.exec = ''
    if ! pw-cli ls Node | grep -q 'node.name = "bounce-soloist"'; then
      pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=bounce-soloist node.description="bounce Soloist capture" media.class=Audio/Sink audio.position=[ FL FR ] object.linger=true }' >/dev/null
    fi
    echo bounce-soloist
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
