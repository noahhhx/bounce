# Roadmap

Outstanding work, grouped by area. Each item is stubbed, missing, or not
yet proven on real hardware.

## Playing audio on real speakers

1. **Sound card output.** Done. `--output alsa` plays through ALSA,
   corrects DAC drift by repeating or dropping single frames, and retries a
   missing or busy device every 2 s. It is proven through PipeWire on a
   laptop, not yet on a Pi, and a real unplug is only covered by a fake.
2. **Output latency per speaker.** Can be set. `SetOutputLatency` (and
   the web UI) stores it per speaker in `fleet.json`, and the client
   starts each chunk that much earlier. Still open: measuring it
   automatically, and proving by ear that it lines up two different sound
   cards. Both wait for a second, different card.
3. **Spotify tested end to end.** Blocked by Spotify, and may need
   Soloist in place of librespot. On 2026-11-29 a phone paired with a
   laptop server over zeroconf, logged in, transferred playback and loaded
   tracks. No track played. Spotify refuses the decryption key for every
   track (`error audio key 0 1`), so librespot decodes the encrypted file
   as garbage and the app skips to the next track. The account is Premium
   (`type: premium` in librespot's trace log), so the account type is not
   the cause. Upstream, the maintainers locked
   [librespot#1649](https://github.com/librespot-org/librespot/issues/1649)
   on 2026-11-07. They say playback is broken for accounts created after
   some cutoff, the cause is on Spotify's side, it affects every librespot
   version, and no workaround is known. 0.8.0 is the latest release. The
   retry PR, [#1763](https://github.com/librespot-org/librespot/pull/1763),
   does not help with code 1. The verify harness only uses the test tone.

   Next steps, in order:

   - Pair an older account with the current librespot source. Upstream
     reports say the failure depends on the account, and an older UK
     family account still played on 0.8.0.
   - Otherwise, prototype
     [Spotify Soloist](https://developer.spotify.com/documentation/soloist),
     Spotify's official headless Connect client, before changing any
     code. It is a closed-source binary with no library and no documented
     PCM output. The likely design runs it as a child process and points
     `--pipewire-device` at a PipeWire null sink. The server records that
     sink's monitor as PCM for `SourceOutput::pcm`, and reads track,
     playback and volume events from its local WebSocket API
     (`--ws 127.0.0.1:0`). Recording the monitor is the fragile part,
     because it relies on output behavior Spotify does not document as an
     API. The first check is whether the recorded monitor holds real
     audio for this account.
   - Soloist constraints. It needs a Soloist API key at every startup,
     and a Premium account must generate the key. Spotify's launch post
     says other accounts, Free or Premium, can then connect. Builds
     expire 90 days after they are built (exit code 10). The binary may
     not be redistributed. Linux builds exist for aarch64, armv7l and
     x86_64 only. The server host needs PipeWire or PulseAudio. The terms
     for rebroadcasting its audio to several speakers have not been
     read.
4. **Sync measured on hardware.** Measure two Pis on Wi-Fi and tune the
   playout delay to match. Through PipeWire, two ALSA clients on one card
   started 0.7 to 6.4 ms apart and took about 3.5 s to slew together.
   After that they stayed within 0.3 ms, including after a 300 ms stall.
   Check whether a Pi's driver places the first chunk better, and tune
   `client-core/src/player/drift.rs` if not.

## Deployment

5. **Cross-compiled builds.** The Zero 2 W (aarch64) is done.
   `cargo build --release -p bounce-client --target aarch64-unknown-linux-gnu`
   works in the devenv shell, and `provisioning/pi/bin/pi deploy` installs
   the result and restarts the service. It runs on a real Zero 2 W against
   Raspberry Pi OS Trixie. Still open: the Zero W (armv6), which this
   setup does not cover.
6. **systemd units.** The client has one on the lab Pi:
   `provisioning/pi/rootfs/etc/systemd/system/bounce-client.service` runs
   `/usr/local/bin/bounce-client` as the `bounce` user with its defaults
   (ALSA, mDNS discovery) and restarts it on exit. Still open: a unit for
   the server, and pointing the client unit at the `current` symlink the
   updater assumes, instead of a fixed path.
7. **Pi setup guide.** `docs/setup/raspberry-pi.md` is a placeholder.
   A development lab Pi can already be provisioned and driven over USB
   with `provisioning/pi/` (see its README). Its image ships the client
   service but not the `bounce-client` binary, which only `pi deploy`
   installs. The lab-only parts (the USB gadget, passwordless sudo) still
   need splitting from what a speaker image needs.
8. **Prebuilt packages.** The docs say you have to build from source.

## Control UI

9. **Web UI.** Done. `web/` is a Leptos page, built to wasm with Trunk
   and served by the server at `/` from `--web-dir`. It lists speakers,
   zones and sources, creates, renames and deletes zones, moves and
   renames speakers, routes zones, sets zone and source volume and output
   latency, shows logs, and forgets offline speakers. It polls
   `/api/state` every second. Still open: health alerts (item 15),
   updates (16–19), an Identify button once the client handles it
   (item 11), and serving it from a package (item 8).
10. **Admin API gaps.** Done. `DeleteZone`, `ForgetClient` (offline
    speakers only) and `SetOutputLatency`. The API types live in
    `common/src/api.rs`, shared by the server and the web UI.

## Speaker commands

11. **The client ignores every command.** `client-core/src/lib.rs:94` drops all
    `ServerMessage::Command`s, so these do nothing:
    - `Identify`, which should play a chime so you can find the speaker
    - `RestartProcess` and `RebootDevice`
    - `CollectDiagnostics` (`MetricsCollector::diagnostics` is also a
      `todo!()`)

## Health and metrics

12. **Client metrics.** `MetricsCollector::sample` in
    `client/src/metrics.rs` is a `todo!()`.
13. **Server metrics storage.** `append_metrics` and `metrics` in
    `server/src/telemetry.rs` are `todo!()`s, and the telemetry task has no
    request type for metrics.
14. **Health rules.** All 12 rules in `server/src/health.rs` are
    `todo!()`s: offline, overheating, throttled, undervoltage, weak Wi-Fi,
    underruns, unstable clock, output unavailable, recent crash, failed
    update, rolled-back update, and not applying config. `Hub::reevaluate`
    is also a stub, and nothing calls it yet.
15. **Alerts in the API**, so the web UI can show them.

## Speaker updates

16. **Server side.** `ReleaseCatalog::publish` in `server/src/updates.rs` is
    a `todo!()`, and the `PublishRelease` admin request only logs a warning.
17. **Client side.** All four methods of the updater in
    `client/src/updater.rs` are `todo!()`s (startup check, fetch, switch,
    confirm healthy and roll back). None of them are wired into `main`.
18. **Release workflow.** Building an artifact, hashing it and publishing
    it to the server.
19. **Docs.** `docs/features/updates.md` is a placeholder.

## Bandwidth

20. **FLAC and Opus encoding.** `server/src/broadcast.rs:137` is a
    `todo!()`, and the client has no decoders. Uncompressed audio is fine
    for a few speakers. Compression starts to matter with more Pis on
    2.4 GHz Wi-Fi.

## Cleanup

21. **Lint suppressions.** Both `server/src/lib.rs` and `client/src/lib.rs`
    (the Linux shell) turn off the unused-variable and dead-code lints with
    `#![expect(…, reason = "sketch: bodies are todo!()")]`. Remove them once
    the stubs are filled in, or the lints will keep hiding real dead code.
22. **Leftover agent worktrees.** There are six under `.claude/worktrees/`.
23. **Verify skill coverage.** Each new feature needs its own recipe under
    `.claude/skills/verify/features/`.

## Speaker platforms

The speaker hardware isn't decided yet. Linux boards (Pi or others) and
the ESP32-S3 with an I2S amp are both candidates, and supporting both is
an option.

24. **Split the client into a portable core and platform shells.** Done.
    `client-core` holds `Device`, `ClockSync`, the link, TCP framing, the
    player with its WAV output, and the log buffer, using only `std`. Each
    shell supplies the output, discovery, client ID, metrics and updater:
    - `client/` is the Linux shell: ALSA, mDNS, `/etc/machine-id`, and
      the metrics and updater stubs. It is the one the verify and pi-lab
      skills run, and it runs on the lab Pi.
    - `client-esp/` is the ESP-IDF shell for an ESP32-S3: Wi-Fi, I2S, and
      the client ID from the factory MAC. Its firmware builds and links
      with the toolchain from `provisioning/esp/`, but it has not run on
      a board.

    Still open: metrics and updates for the ESP shell (NVS, A/B OTA
    partitions with rollback).
25. **ESP32 trial.** Flash `client-esp` to an ESP32-S3 devkit with a
    MAX98357A, check that it joins the server, syncs its clock and plays
    the test tone, and record it next to a WAV client to measure the
    offset over several minutes. Still to check:
    - The I2S sink's clock. It assumes the nominal sample rate because the
      DMA ring reports nothing about what it has played. If the offset
      drifts, count the driver's `on_sent` events instead.
    - Discovery. The server address is fixed at build time. Try `mdns-sd`
      on lwIP, with ESP-IDF's mDNS as the fallback.
    - Wi-Fi setup over BLE or SoftAP. The credentials are fixed at build
      time for now.
    - Memory. The player queues up to 256 chunks (about 490 KB), which
      needs the devkit's PSRAM.

    The result decides whether 5–7 still matter or need ESP32 versions.

## Suggested order

- **25** before 5–7, since it decides which platforms those cover.
- **2–4** turn it into a working speaker system.
- **5–7** make it installable on Pis.
- **9** is done. **15** is the next thing it should show.
- **11–15** make problems visible once speakers are mounted on walls.
- **16–19** make it maintainable without SSH.
- **20** can wait until bandwidth becomes a problem.
