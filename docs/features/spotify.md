# Spotify Connect

The server shows up in the Spotify app as a Connect device, in the same
list as your phone and other speakers. When you pick it, Spotify plays on
the server, and the server sends the audio to every room routed to it.

Bounce runs [Spotify Soloist](https://developer.spotify.com/documentation/soloist),
Spotify's headless Connect client, for each Spotify source. Spotify plays on
one device at a time for each account.

## What you need

- A Spotify Premium account.
- A server host that runs PipeWire, with `pw-cli` and `pw-record` on its
  `PATH`. Soloist plays into a PipeWire sink that the server creates and
  records. PulseAudio is not enough: it silences the track after a track
  ends.
- The `soloist` binary.
- An API key from Spotify for your account.

Spotify does not let anyone redistribute the Soloist binary, and each build
stops working after 90 days. Bounce never ships it. When a build has expired,
Soloist exits with code 10, and the server logs `Soloist build expired, run
soloist-fetch` and does not restart it. Fetch a new build and restart the
server.

## Fetch Soloist

In the repository's development shell, `soloist-fetch` downloads the build
for this machine into `.devenv/state/soloist`. Run it again to update. Pass
`--soloist .devenv/state/soloist/soloist` to the server.

On another host, download the build for its CPU and unpack it:

```sh
curl --fail --location -o soloist.tar.gz \
  https://soloist-builds.spotifycdn.com/soloist_release_x86_64.tar.gz
tar -xzf soloist.tar.gz soloist
```

Use `soloist_release_arm64.tar.gz` on a 64-bit ARM host. The ARM build
needs glibc 2.41, which is Raspberry Pi OS Trixie or Debian 13. Put the
binary on the server's `PATH`, or pass its path with `--soloist <path>`.

## Set up the API key

Each Spotify source keeps its own Soloist data in
`<data-dir>/spotify/<name-slug>`. The slug is the device name in lowercase,
with each run of other characters turned into `-`. `Living Room` becomes
`living-room`. Run this once for each source, with the same data dir that you
pass to the server, and paste the key on standard input:

```sh
soloist setup-api-key -D /var/lib/bounce/spotify/living-room
```

The server never takes the key from a flag. The key is tied to the device
that stored it, so a copy of the directory under another `.device_id` does
not work. Keep the directory, and the server keeps the pairing across
restarts.

## Cast from the Spotify app

1. Start the server with a Spotify source:

   ```sh
   bounce-server --source "spotify:Living Room" --data-dir /var/lib/bounce
   ```

2. Open the Spotify app on a device on the same network as the server.
3. Open the device picker, and pick **Living Room**.

The first time, the app pairs with the device. After that, the saved session
restores on every start and needs no phone.

Picking the device does not choose which rooms play. A room plays Spotify
only after you route its zone to the Spotify source. See
[Zones](zones.md). Pause, skip and the volume slider in the app act on every
room routed to the source. The source volume in the [web UI](web-ui.md)
moves the app's slider, too.

## Add more than one Spotify device

Pass `--source` once for each device. Each one is a separate source with its
own name in the Spotify app, its own API key and its own PipeWire sink:

```sh
bounce-server --source spotify:Downstairs --source spotify:Upstairs
```

Sources get IDs in the order of the flags, starting at `0`. Each device's
data dir follows its name, not its place in the flags, so reordering the
flags keeps every pairing.

## Pairing and the firewall

Soloist picks its pairing port at random each time it starts, so no fixed
port can be opened for it. The app finds the device over mDNS (UDP 5353),
then sends its pairing request to that port. Only the first pairing needs
it. Find the port with `ss -ltnp | grep soloist` and open it in the
firewall until the app has paired.

After that, the device needs no inbound port. Soloist restores the saved
session at start, and the app lists the device and plays to it through
Spotify's servers. This was tested on 2026-12-11. After a restart, with
the new pairing port closed, the app listed the device after a full
restart of the app, and played to it.

## PipeWire configuration

Soloist plays through PipeWire only if it finds PipeWire's `client.conf`.
Otherwise it falls back to PulseAudio and ignores the sink. For each source
the server builds a config dir at `<data-dir>/spotify/<name-slug>/pipewire`
and passes it to Soloist as `PIPEWIRE_CONFIG_DIR`. The dir holds a copy of
the first `client.conf` the server finds, and a rule that holds Soloist's
stream at full level. Without the rule, Soloist scales the stream by the
Spotify volume, and Bounce would apply the volume twice.

The server looks for `client.conf` in these places, in this order:

1. The directory from `--pipewire-conf-dir <path>`.
2. The directory in the `PIPEWIRE_CONFIG_DIR` environment variable.
3. `/etc/pipewire`.
4. `/usr/share/pipewire`.

If it finds none, the source does not start, and the log names the paths
that it searched. On NixOS the file is in the PipeWire package. Find the
directory with
`dirname "$(dirname "$(readlink -f "$(which pw-record)")")"/share/pipewire`
and pass it with `--pipewire-conf-dir`.

## Fix a source that does not play

- Run the server with `RUST_LOG=debug`. Soloist then logs verbosely to the
  same stream as the server.
- `Soloist exited: exit status: 1` over and over usually means a missing or
  unreadable API key, or another Soloist that holds the data dir.
- When Soloist or `pw-record` stops, the server stops the stream, then
  restarts both, after 1 s at first and up to 30 s between tries.

## Use the test tone

The test tone source plays a 440 Hz tone with a click once per second. Use
it to check speakers and sync without a phone or a Spotify account. It is
the default source:

```sh
bounce-server --source test-tone
```
