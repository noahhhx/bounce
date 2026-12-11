# Run the server

The server sends audio to every speaker and keeps the list of speakers and
rooms.

## Build the server

Clone the repository and build the `bounce-server` binary:

```sh
git clone https://github.com/noahhhx/bounce.git
cd bounce
cargo build --release -p bounce-server
```

The binary is `target/release/bounce-server`.

Then build the web UI. It needs [Trunk](https://trunkrs.dev/), the
`wasm32-unknown-unknown` Rust target, and `wasm-bindgen-cli`:

```sh
cd web && trunk build --release && cd ..
```

Trunk writes the page to `web/dist`.

## Start the server

The server stores its state in `/var/lib/bounce` by default. To run it as
a user that cannot write there, pass a different directory:

```sh
target/release/bounce-server --data-dir ~/.local/share/bounce --web-dir web/dist
```

When both ports are open, the server prints one line:

```text
bounce-server ready session=0.0.0.0:7700 http=0.0.0.0:7701
```

The server plays a test tone by default. To cast from the Spotify app
instead, add a Spotify source. It needs PipeWire, the Soloist binary and an
API key. See [Spotify Connect](../features/spotify.md).

## Open the ports

If the server machine runs a firewall, allow these ports from your local
network:

| Port | Protocol | Used by |
|---|---|---|
| 7700 | TCP | Speakers, for the audio stream and control messages |
| 7701 | TCP | The web UI and the HTTP API |
| 5353 | UDP | mDNS, so the speakers can find the server |

A Spotify source needs the app to reach the server host to pair the first
time. See [Spotify Connect](../features/spotify.md#pairing-and-the-firewall).

## Check the server

Open `http://localhost:7701/` in a browser. A new server shows no
speakers, an **Add zone** box, and one test tone source.

To check from a terminal instead, ask the server for its state:

```sh
curl http://localhost:7701/api/state
```

The response lists the speakers, the rooms, and the sources.

## Next step

[Add a speaker](speakers.md).

For every server option, see the [server command line](../reference/server.md).
