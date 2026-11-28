# bounce-client-esp

The speaker client for an ESP32-S3 with a MAX98357A I2S amplifier. It is
a thin shell around `client-core`, which does all the protocol, clock and
playback work. This crate adds:

- Wi-Fi in station mode. The link rejoins the access point before each
  connect.
- I2S output at 48 kHz, 16-bit stereo, advertised as the output `i2s`.
- The client ID, taken from the factory MAC address. It survives a reflash.
- The boot ID, taken from the hardware random number generator.

It is not a workspace member. It builds with Espressif's Xtensa Rust
toolchain, so `cargo` at the repo root never builds it.

## Status

The firmware builds and links, but it has not run on hardware yet. That
trial is ROADMAP item 25. These parts are still open:

- The I2S sink keeps its own play head at the nominal sample rate, because
  the DMA ring reports nothing about what it has played. Item 25 measures
  how far this drifts against a WAV client.
- The server address and Wi-Fi credentials are fixed at build time. There
  is no mDNS discovery and no BLE or SoftAP setup yet.
- There are no metrics and no OTA updates.

## Wiring

| MAX98357A | ESP32-S3 |
|---|---|
| BCLK | GPIO 4 |
| LRC | GPIO 5 |
| DIN | GPIO 6 |
| VIN, GND | 5V, GND |

## Build

Install the toolchain once, in about a minute. It takes about 6 GB under
`$BOUNCE_ESP_HOME` (default `~/.cache/bounce/esp`) and needs nix-ld:

```sh
provisioning/esp/setup.sh
```

Then build from a shell that has sourced `env.sh`. The first build clones
ESP-IDF v5.5.5 and takes about two minutes:

```sh
. provisioning/esp/env.sh
cd client-esp
BOUNCE_WIFI_SSID=<ssid> BOUNCE_WIFI_PASSWORD=<password> \
  BOUNCE_SERVER=<server ip>:7700 cargo build --release
```

`cargo run --release` flashes the board over USB and opens the serial
monitor through `espflash`.
