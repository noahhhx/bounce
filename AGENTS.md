# AGENTS.md

This file orients AI agents (and humans) to working in the `bounce` repository.
Read this before doing anything else.

## What this project is

Bounce is a self-hosted, Sonos-like whole-home audio system, built as a Rust
workspace. The `server` crate acts as a Spotify Connect target (via
Soloist, Spotify's headless Connect client) and broadcasts the audio stream to lightweight clients (e.g. on
Pi Zeros attached to speakers). The `web` crate is a Leptos UI that controls
which clients/zones play and at what volume. The `common` crate holds the
protocol and domain types shared across the workspace, including the
HTTP API types in `common/src/api.rs` that the server and the web UI both
use. The web UI builds to wasm with `trunk build` in `web/`, using the
target and tools from the devenv shell, and the server serves `web/dist`
through `--web-dir`.

The speaker client is split in three. `client-core` is the portable part:
device state, clock sync, the link, the player and the log buffer, using
only `std`. `client` is the Linux shell (ALSA, mDNS, `/etc/machine-id`),
and the one the verify and pi-lab skills run. `client-esp` is the ESP-IDF
shell for an ESP32-S3 with an I2S amp. It builds with its own toolchain
and is not a workspace member, so `cargo` at the root never builds it.

## Verifying changes

- `.claude/skills/verify/SKILL.md` runs the server and clients together
  on this machine over loopback. Use it for any change to the crates.
- `.claude/skills/pi-lab/SKILL.md` drives a real Raspberry Pi plugged in
  over USB. Use it to provision, check or test on hardware.
  `provisioning/pi/README.md` explains how the image, the USB link and
  the host profile work.
