# Web UI

The web UI is a page the server serves on its HTTP port. Open it in a
browser on any device on your network:

```text
http://<server>:7701/
```

The page needs no login. Anyone on your network can open it and change
what plays.

## What you can do

- **See every speaker.** Each speaker shows whether it is online, its
  hostname, its version, and what it is doing: idle, buffering, playing,
  or that its sound card is missing.
- **Create a zone.** Type a name under **Add zone**. A new zone starts at
  volume 50 and plays nothing.
- **Rename a zone or a speaker.** Click its name, type, and press Enter.
- **Move a speaker.** Open the speaker's **Settings** and pick a zone.
  Speakers in no zone are listed under **Not in a zone**.
- **Pick what a zone plays.** Choose a source under **Plays**. The zone
  card shows the source and, for Spotify, the current track.
- **Set volume.** Each zone has a volume slider, and each source has one
  under **Sources**. A speaker plays at the source volume scaled by its
  zone volume. See [Volume](volume.md).
- **Set output latency.** In a speaker's **Settings**, enter the delay of
  its sound card and amplifier in milliseconds. See
  [Multi-room sync](sync.md#speakers-with-different-sound-cards).
- **Read a speaker's logs.** In a speaker's **Settings**, click
  **Show logs**. See [Speaker logs](logs.md).
- **Delete a zone.** Click **Delete**, then click again to confirm. Its
  speakers move to **Not in a zone** and stop playing.
- **Forget a speaker.** Only an offline speaker has **Forget speaker**.
  Click it twice to remove the speaker and its name, zone, and latency. If
  the speaker connects again, it comes back with no zone.

The page asks the server for its state once a second, so a change made in
another browser, or through the [HTTP API](../reference/http-api.md), shows
up within a second.

## Build the web UI

The server serves the files in `--web-dir`, which defaults to
`/usr/share/bounce/web`. Build them with
[Trunk](https://trunkrs.dev/), which needs the `wasm32-unknown-unknown`
Rust target and `wasm-bindgen-cli`. The repository's devenv shell provides
all three.

```sh
cd web
trunk build --release
```

Trunk writes the page to `web/dist`. Pass that directory to the server,
or copy it to `/usr/share/bounce/web`:

```sh
bounce-server --web-dir web/dist
```

If the directory has no `index.html`, the page returns `404 Not Found`.
The HTTP API still works.
