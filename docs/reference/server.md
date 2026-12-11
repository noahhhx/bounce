# Server command line

```text
bounce-server [--listen <addr>] [--http <addr>] [--data-dir <path>] [--web-dir <path>] [--no-mdns] [--source <spec>]... [--soloist <path>] [--pipewire-conf-dir <path>]
```

| Option | Default | Description |
|---|---|---|
| `--listen <addr>` | `0.0.0.0:7700` | The address speakers connect to. Port `0` picks a free port. |
| `--http <addr>` | `0.0.0.0:7701` | The address of the [web UI](../features/web-ui.md) and the [HTTP API](http-api.md). Port `0` picks a free port. |
| `--data-dir <path>` | `/var/lib/bounce` | The directory for saved state. The server creates it if it does not exist. |
| `--web-dir <path>` | `/usr/share/bounce/web` | The built [web UI](../features/web-ui.md), served at `/`. |
| `--no-mdns` | Off | Do not advertise the server to speakers over mDNS. Speakers then need `--server`. |
| `--source <spec>` | `test-tone` | A source. Repeat the option to add more. Source IDs follow the order of the options, from `0`. |
| `--soloist <path>` | `soloist` | The Soloist binary that every Spotify source runs. The default finds it on `PATH`. |
| `--pipewire-conf-dir <path>` | Off | A directory with PipeWire's `client.conf`, which the Spotify sources search first. They then search `$PIPEWIRE_CONFIG_DIR`, `/etc/pipewire` and `/usr/share/pipewire`. |

## Source specs

| Spec | Source |
|---|---|
| `spotify:<name>` | A Spotify Connect device named `<name>`, played by [Soloist](../features/spotify.md) into a PipeWire sink named `bounce-spotify-<name-slug>`. The name needs at least one ASCII letter or digit. |
| `test-tone` | A 440 Hz tone at 48 kHz with a click once per second. |

## Output

When both listeners are bound, the server prints one line to standard
output:

```text
bounce-server ready session=<addr> http=<addr>
```

With port `0`, this line is the only way to learn the chosen ports.

The server logs to standard error. Set `RUST_LOG` to change the level, for
example `RUST_LOG=debug`. The default is `info`.

## Files

| Path | Contents |
|---|---|
| `<data-dir>/fleet.json` | Speakers, zones, speaker names, and output latencies. |
| `<data-dir>/spotify/<name-slug>/` | One Spotify source's Soloist data: the API key, the saved session, a cache, and the PipeWire config dir. |

## Exit status

The server exits with status 2 on an unknown option or a malformed value.
