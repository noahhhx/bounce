# Plan: replace librespot with Spotify Soloist

Spotify refuses librespot's audio keys for accounts created after a cutoff
in 2024–2025 ([librespot#1649](https://github.com/librespot-org/librespot/issues/1649)).
Spotify says the phase-out is deliberate. This plan moves the `spotify`
source from librespot to
[Spotify Soloist](https://developer.spotify.com/documentation/soloist),
Spotify's official headless Connect client.

The plan is a working document, not a record. S4, the last PR, deletes
this file, its `exclude_docs` entry in `mkdocs.yml`, and its link in
`docs/plan.md`. S4 deletes them even though its own boxes live in this
file. Record S4's results in its PR description instead. The commit
history keeps the record of the migration.

## What changes

The server stops linking librespot. For each `--source spotify:<name>`,
the server runs three things:

- A `soloist` child process that plays into a PipeWire null sink.
- A `pw-record` child process that records the sink's monitor and writes
  PCM to the server on stdout.
- A WebSocket client on Soloist's local API. The client turns Soloist's
  events into `SourceEvent`s, and it sends `SourceControl::SetVolume` as
  a `set_volume` command.

The broadcaster, hub, clients, and web UI do not change. They see the same
`Source` trait as before.

The default source changes from `spotify:Bounce` to `test-tone`. A Soloist
source needs PipeWire, a downloaded binary, and an API key. A plain
`bounce-server` must still start on a fresh host.

## PRs in landing order

| PR | Change | Depends on |
|---|---|---|
| S1 | Soloist in devenv, and this plan | trunk |
| S2 | Remove librespot | S1 |
| S3 | Soloist source behind `--source spotify:<name>` | S2 |
| S4 | Verify recipe, roadmap, and deletion of this plan | S3 |

The PRs land in sequence, and each one branches from the one before it.
There is no parallel work.

S2 breaks Spotify on purpose. Between S2 and S3, `--source spotify:<name>`
fails at config parsing with a clear error. Spotify playback is already
broken for the test account, so the gap loses nothing. A temporary
`soloist:` source kind that lives next to librespot would only become
compatibility code to delete later.

## Results of the prototype

These results come from a run on 2026-12-11 on the NixOS laptop, with
Soloist `2.0.0.22` and a real Premium account. The throwaway scripts are
in `/tmp/soloist-proto/`, and they are not in the repo.

- **Audio.** A recording of the `bounce-soloist` null sink had sound
  while Soloist played, and silence within 2 s of a pause.
- **Events.** `playback_changed` (`buffering`, `playing`, `paused`,
  `idle`), `track_changed` (name, artist, album, cover URLs, duration),
  and `volume_changed` (0 to 100) arrived for every action.
- **Unity gain.** Without a PipeWire rule, Soloist scales its stream.
  Volume 20 recorded at 0.008× the level of volume 100. A
  `client.conf.d` rule with `channelmix.min-volume = 1.0` and
  `channelmix.max-volume = 1.0` holds the recording flat at both volumes.
  The rule must match `application.name = "Spotify"`. A match on
  `application.process.binary` did not apply.
- **PipeWire config.** Soloist uses PipeWire only when it finds
  `client.conf`. Otherwise it falls back to PulseAudio and ignores
  `--audio-device`. On NixOS, set `PIPEWIRE_CONFIG_DIR`.
- **Volume set outside Spotify.** Writing the stream volume with `wpctl`
  made Soloist report `volume 100` to the app. Send volume through
  `set_volume` only.
- **Session.** After one pairing, a restart restored the session without
  the app.
- **`pw-record` to stdout.** This command wrote 349,864 bytes in 2 s,
  which is 99% of 2 s of 44.1 kHz stereo `s16`:

  ```sh
  pw-record --target <sink> -P '{ stream.capture.sink=true }' \
  	--format s16 --rate 44100 --channels 2 --raw -
  ```

### Constraints that the code cannot remove

- Each user needs Premium, their own API key, and a new Soloist build
  every 90 days. A build that has expired exits with code `10`. The
  binary cannot be redistributed, so bounce fetches it and never ships it.
- Soloist picks its LAN address and its zeroconf port when it starts. The
  port is random ([soloist#4](https://github.com/spotify/soloist/issues/4)).
  On the first run, the laptop advertised its Tailscale address, and the
  firewall dropped the pairing port.
- The server host needs PipeWire. PulseAudio output silences the track
  after a track ends naturally
  ([soloist#15](https://github.com/spotify/soloist/issues/15)).
- The aarch64 build needs glibc 2.41, which means Raspberry Pi OS Trixie.
  This matters only if the server runs on a Pi.
- Spotify Connect plays on one device at a time for each account.

### Still unproven

- **Pairing after a restart with the firewall closed.** The guess is
  that a paired device is reachable through Spotify's cloud and needs no
  inbound port. If not, the server needs a firewall rule for each random
  port. S3 scenario 6 checks this.
- **A base `client.conf` on a host other than NixOS.** S3 checks this on
  Raspberry Pi OS Trixie or Debian 13.
- **Terms.** No one has read Spotify's terms for sending Soloist's audio
  to several speakers.

## S1: Soloist in devenv, and this plan

- [x] Depends on: trunk.
- [x] Files: `devenv.nix`, `docs/soloist-migration.md`, `mkdocs.yml`
      (`exclude_docs`), and `docs/plan.md` (step 5 links here).
- [x] Change: add `soloist-fetch`, `soloist`, and `soloist-sink` to
      devenv. These scripts exist now as an uncommitted diff.
      `soloist-fetch` downloads and patches the x86_64 build into
      `$DEVENV_STATE/soloist`. The `soloist` wrapper sets
      `PIPEWIRE_CONFIG_DIR` to a store path that holds the unity-gain
      rule. `soloist-sink` creates the `bounce-soloist` null sink.
- [x] Result: in a fresh shell, `soloist-fetch && soloist --version`
      prints a version, and `soloist-sink` run twice leaves one sink.
- [x] Verification (unit): `devenv shell -- true` evaluates, and
      `mkdocs build --strict` passes.
- [x] Verification (live): run `soloist -n test -d bounce-soloist`. Its log
      shows `PipeWire: device: bounce-soloist`. With a paired session,
      run `soloist ctl activate`, then `soloist ctl play`. Record the sink
      with the `pw-record` command above. Pass: the RMS is above 0, and
      it differs by less than 2× between `soloist ctl volume 20` and
      `soloist ctl volume 100`.
      Result (2026-12-11): RMS 4850 at volume 100 and 4203 at volume 20.
- [x] Verification (perf): none. S1 changes no server code.

## S2: Remove librespot

- [x] Depends on: S1.
- [x] Files:
  - `server/src/source/spotify.rs` (delete).
  - `server/src/source/mod.rs`, for `SourceConfig::Spotify` and the
    mDNS-abort note on `Source::stop`.
  - `server/src/config.rs`.
  - `server/src/main.rs`.
  - `server/src/lib.rs`, for the "librespot needs it" note.
  - `server/src/broadcast.rs`, for the `MAX_SLIP` comment that cites the
    Spotify sink's 150 ms lead.
  - `server/Cargo.toml` and `Cargo.lock`.
  - `docs/setup/server.md`, `docs/reference/server.md`, and
    `docs/features/spotify.md`, for the new default source and the
    removal of port 7702. `docs/features/spotify.md` says that Spotify
    is being rebuilt on Soloist.
- [x] Change:
  - Delete the librespot source.
  - Drop the `librespot`, `sha1`, and `futures-util` dependencies.
  - Drop `FIRST_ZEROCONF_PORT`, `SpotifyConfig`, and `Bitrate`.
  - Make `test-tone` the default source.
  - Add a `ConfigError` variant for a source that is not available.
    `parse_source` returns it for `spotify:<name>`, and the message says
    "the Spotify source is being rebuilt on Soloist".
  - Keep `SourceKind::Spotify` in `common/src/api.rs`, because S3
    reuses it.
- [x] Result: `cargo tree -p bounce-server | grep -c librespot` prints
      `0`.
- [x] Verification (unit): `cargo test --workspace` passes, and the
      clippy and rustfmt hooks pass.
  - Delete `each_spotify_source_pairs_on_its_own_port` and
    `spotify_cache_follows_data_dir_given_after_source`.
  - Rewrite `defaults_to_one_spotify_device_named_bounce` to assert the
    `test-tone` default.
  - Rewrite `sources_keep_flag_order` with `test-tone` specs only.
  - Add a test that `spotify:Den` returns the new error.
- [x] Verification (live):
  - The verify skill (`.claude/skills/verify/SKILL.md`) passes with
    `--source test-tone`.
  - A plain `bounce-server` starts and plays the test tone.
  - `bounce-server --source spotify:Bounce` exits non-zero and prints
    the new error.
- [x] Verification (perf): none. Removing a dependency cannot make the
      server slower, so a perf box could not fail.

## S3: Soloist source

- [x] Depends on: S2.
- [x] Files:
  - `server/src/source/spotify.rs` (new body).
  - `server/src/source/mod.rs`.
  - `server/src/config.rs` and `server/src/main.rs`.
  - `server/Cargo.toml`, for a WebSocket client crate such as
    `tokio-tungstenite`.
  - `docs/features/spotify.md`, `docs/setup/server.md`,
    `docs/setup/index.md`, and `docs/reference/server.md`.
- [x] Change: the source has five parts.
  - **Naming.** Key each source's data dir and sink by its device name,
    not by its index. Use `<data-dir>/spotify/<name-slug>/` and the sink
    `bounce-spotify-<name-slug>`. Reordering `--source` flags then keeps
    each device's pairing and API key.
  - **A pure reducer.** It takes the time and either a parsed Soloist
    event or a timer tick. It returns the `SourceEvent`s to emit and the
    next deadline. It does no I/O.
    - `playing` starts a stream at 44.1 kHz stereo.
    - `paused` and `idle` stop the stream, as librespot's sink did on a
      pause.
    - A `buffering` between two `playing`s does not stop the stream.
    - An `idle` stops the stream only after 250 ms without a `playing`.
      The prototype saw an 80 ms `idle` during a device transfer.
    - `track_changed` maps to `Track`.
    - `volume_changed` maps to `VolumeChanged`. Both sides use 0 to 100,
      so the mapping is 1 to 1 with `Volume`. The hub only stores the
      value (`server/src/hub.rs`), so the echo of a `set_volume` does
      not loop.

    Parse the JSON into typed events at the WebSocket boundary. Drop
    unknown event types with a debug log.
  - **PCM.** Read `pw-record` stdout all the time. Forward samples to
    `SourceOutput::pcm` only while a stream is open, and drop them
    otherwise. Reading all the time means a resume never replays
    buffered audio. The reducer opens the stream before it forwards the
    first samples after `playing`. `pw-record` paces itself, so the
    source does no clock work of its own.
  - **PipeWire config.** Build a config dir under the source's data dir.
    It holds the unity-gain rule in `client.conf.d/`, and a copy of the
    first `client.conf` that the server finds. The server searches
    `--pipewire-conf-dir`, then `$PIPEWIRE_CONFIG_DIR`, then
    `/etc/pipewire`, then `/usr/share/pipewire`. If no `client.conf` is
    found, the source fails at startup and names the paths that it
    searched. Pass the dir to Soloist as `PIPEWIRE_CONFIG_DIR`.
  - **Supervision.** Run these steps on every start and restart:
    1. Create the null sink, unless the sink exists already.
    2. Delete a stale `ws.port` from the data dir.
    3. Start `soloist -n <name> -D <dir> -d <sink> -w 127.0.0.1:0`.
       Wait up to 10 s for a new `ws.port`.
    4. Start `pw-record` with the command in the prototype results.

    Start both children with `kill_on_drop` and `PR_SET_PDEATHSIG`, so a
    killed server leaves no Soloist that holds the data dir.

    When either child exits, or the WebSocket closes, do three things.
    Call `stop_stream`, stop the other child, and restart from step 1
    with backoff that ends at 30 s. Soloist exit code `10` is the one
    exception. On code `10`, log "Soloist build expired, run
    soloist-fetch" and do not restart.

    `stop()` sends SIGINT to both children and waits for them. It
    finishes within the 5 s shutdown deadline in `main.rs`.
  - **Configuration.** Add `--soloist <path>`, with `soloist` on `PATH`
    as the default. The API key comes from running
    `soloist setup-api-key -D <dir>`, never from a flag.
    `docs/features/spotify.md` documents three things:
    - Running that command.
    - Fetching the binary on a host other than NixOS.
    - The pairing port. Fill this in from the result of scenario 6.
- [ ] Result: picking the device in the Spotify app plays on every
      speaker routed to the source. Pause, skip, and volume in the app
      act on those speakers.
      Not ticked: no phone was available, so every action came from
      `soloist ctl`, which sends the same Connect commands as the app.
      The live scenarios below show each of them reaching the speakers.
- [x] Verification (unit):
  - Reducer tests that feed in the event sequences captured in the
    prototype and assert the `SourceEvent`s that come out. Cover play,
    pause, skip, and a volume change. Cover an `idle` of 80 ms, which
    must not stop the stream, and an `idle` of 300 ms, which must stop
    it. Assert behavior only. Do not assert how the reducer stores its
    state.
  - A volume round trip from `Volume` to `set_volume` and back.
  - A data-dir test: `--data-dir` given after `--source spotify:Den`
    still sets the Soloist data dir.
  - A naming test: swapping two `--source spotify:` flags keeps each
    device's data dir.

  Result (2026-12-11): `cargo test --workspace` passes, with 86 tests in
  `bounce-server`. The reducer tests replay trimmed
  captures of the prototype's event streams
  (`server/src/source/spotify/fixtures/`). `cargo clippy` with the hook's
  arguments, `cargo fmt --check` and `mkdocs build --strict` pass.
- [ ] Verification (live), with each scenario run against the real
      account and one `bounce-client` on loopback:
  1. Pair, then play for 30 s. Pass: the client logs a stream start, and
     its output RMS is above 0.
      Result (2026-12-11): pass. The session came from a copy of the
      paired data dir, so no phone paired. After `soloist ctl activate` and
      `play`, `/api/state` showed the client `Playing` on a new stream. The
      client has no log line for a stream start, so this and the WAV stand
      in for one. Its WAV had RMS 1906, 2405 and 2588 in three 10 s
      windows, with a peak of 8781.
  2. Move the app's volume from 100 to 20. Pass: `/api/state` shows the
     source volume at 20, and the client's output RMS drops. The capture
     level stays flat.
      Result (2026-12-11): pass, with `soloist ctl volume 20` as the
      slider. `/api/state` went from 100 to 20. The client's RMS fell from
      2518 to 480 (0.19×). The `pw-record` capture of the sink stayed at
      4912 and 4524.
  3. Move the source volume in the web UI. Pass: the Spotify app's
     slider moves to match.
      Result (2026-12-11): pass, read with `soloist ctl now` in place of
      the app. `SetSourceVolume` 65 and then 35 showed Soloist at 65 and 35
      within 1.5 s. `/api/state` ended at 35, so the echo did not loop.
  4. Pause for 5 s, then resume. Pass: one stream stop and one stream
     start. The first second after the resume contains no audio from
     before the pause.
      Result (2026-12-11): pass. Polling `/api/state` every 100 ms saw
      one `stream: null` and then one new stream id. The first 2 s of the new
      WAV contained none of 6 windows of 0.1 s taken from the last 3 s of the
      old one, so no audio from before the pause came back.
  5. Skip. Pass: `/api/state` shows the new track name.
      Result (2026-12-11): pass. `/api/state` went from "Caraphernelia" to
      "My Apocalypse", with its artist, album and 283 s duration. The
      stream stayed open across the skip.
  6. Restart the server with the pairing port closed in the firewall.
     Pass: the app still lists the device and plays to it. If this
     fails, record the result here, and decide on a firewall rule before
     merge.
      Result (2026-12-11): not run. It needs the phone and a firewall
      rule on the host. `docs/features/spotify.md` says that it is untested.
  7. Run two `--source spotify:` devices. Pass: both appear in the app.
     Moving playback from one to the other stops the stream on the first
     and starts it on the second.
      Result (2026-12-11): not proven. A second device needs its own
      `.device_id`, and Soloist cannot read the stored API key under a new
      id (`cannot read stored API key: Invalid argument`). The plaintext key
      was not at hand to run `setup-api-key` again. With both dirs under one
      id, the server ran two Soloists, two sinks and two `pw-record`s. Each
      zone's client got its own stream and audio (RMS 770 and 648). Spotify
      saw one device, though, and `activate` on the second left the first
      active, so a transfer between two devices was not exercised.
  8. Kill the `soloist` child with `kill -9`. Pass: the source stops its
     stream, restarts Soloist within 30 s, and plays again after you
     pick the device.
      Result (2026-12-11): pass. `/api/state` showed no stream half a
      second after the `kill -9`. Soloist was back after 1.1 s and 1.2 s in
      two runs. After `activate` and `play` there was a new stream.
  9. Kill the server with `kill -9`. Pass: no `soloist` or `pw-record`
     process remains.
      Result (2026-12-11): pass, with two sources. No `soloist`,
      crashpad handler or `pw-record` was left 1.5 s after `kill -9`.
  10. On Raspberry Pi OS Trixie or Debian 13, start a Soloist source
      without `--pipewire-conf-dir`. Pass: Soloist logs
      `PipeWire: device: bounce-spotify-<name-slug>`.
      Result (2026-12-11): pass in a `debian:trixie` container (glibc
      2.41, PipeWire 1.4.2), with the host's Nix-built server and Soloist
      mounted in, and not on a Pi. With no `--pipewire-conf-dir`, the server
      found `/usr/share/pipewire/client.conf`, built the config dir, and
      Soloist logged `Using Pipewire` and
      `PipeWire: device: bounce-spotify-docker-test`. Soloist logs these
      only with `RUST_LOG=debug`, which makes the server pass `-v`. Soloist
      stayed in `buffering` for the 8 s of the run, so no audio reached
      the sink there.
- [x] Verification (perf):
  - Over 60 s of playback, measure the CPU of the server, `soloist`,
    and `pw-record` together with `pidstat`. Record the number here.
    This PR fails the box if the total is above 25% of one laptop core.
    The 25% budget is a guess. Librespot gives no baseline, because it
    loads no track for this account.
  - Over the same 60 s, log the gaps between `pw-record` chunks. This
    PR fails the box if any gap is longer than 250 ms. That is
    `MAX_SLIP` in `server/src/broadcast.rs`, and a longer gap restarts
    the broadcast timeline.

  Result (2026-12-11), release build with one client on loopback.
  `pidstat` is not installed, so the CPU comes from `utime + stime` in
  `/proc/<pid>/stat` over 60 s of playback.

  | Process | CPU, % of one core |
  |---|---|
  | `bounce-server` | 0.93 |
  | `soloist` | 2.12 |
  | `pw-record` | 0.47 |
  | Total | 3.52 |

  A debug build of the server used 5.0% for itself, 7.3% in total. Both
  are under the 25% budget. The server read `pw-record` 216 times in every
  5 s window, about 4 KB each, and the longest gap between two reads was
  43 ms in all 12 windows. That is under the 250 ms limit. The gap log was
  a temporary change that is not in the commit.
- [ ] Operator review before merge. S3 changes how the user pairs and
      sets up the device.

## S4: Verify recipe, roadmap, and deletion of this plan

- [ ] Depends on: S3.
- [ ] Files:
  - `.claude/skills/verify/SKILL.md`.
  - `ROADMAP.md`, item 3.
  - `docs/plan.md`, step 5.
  - `AGENTS.md`, "via librespot".
  - `server/Cargo.toml`, the description.
  - `devenv.nix`, the comments that mention librespot.
  - `mkdocs.yml`, the `exclude_docs` entry.
  - `docs/soloist-migration.md` (delete).
- [ ] Change:
  - Add a Soloist recipe to the verify skill. When a paired data dir
    exists, the recipe drives play, volume, and pause with `soloist ctl`
    and checks the client's RMS. When no paired data dir exists, the
    recipe skips with a message.
  - Rewrite ROADMAP item 3 and plan step 5 to describe what exists.
  - Replace "librespot" with "Soloist" in `AGENTS.md`, the server crate
    description, and `devenv.nix`.
  - Delete this file, its `exclude_docs` entry, and its link in
    `docs/plan.md`.
- [ ] Result:
  - `git grep -i librespot -- ':!Cargo.lock'` prints nothing.
  - `git grep soloist-migration` prints nothing.
  - `docs/soloist-migration.md` does not exist.
- [ ] Verification (unit): `mkdocs build --strict` passes, and
      `cargo test --workspace` passes.
- [ ] Verification (live): the verify skill's Soloist recipe passes on
      the laptop.
- [ ] Verification (perf): none. S4 changes no runtime code.
