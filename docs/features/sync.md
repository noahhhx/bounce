# Multi-room sync

Every speaker that plays the same source plays the same sample at the same
moment. This holds when the speakers are in different zones, when a speaker
joins in the middle of a song, and when a speaker reconnects. You can walk
from one room to the next and hear no echo.

You do not need to set anything up. To play two rooms in sync, route both
zones to the same source. See [Zones](zones.md).

## How it works

The server stamps each piece of audio with the time to play it, about one
second ahead. Each speaker keeps track of how far its own clock is from the
server's clock, and plays each piece at the stamped time. The one-second
delay gives every speaker time to receive the audio before it plays.
Because of this delay, a pause or a skip in the Spotify app takes about one
second to reach the speakers.

## Speakers with different sound cards

A sound card and an amplifier add their own delay between receiving audio
and making a sound. Speakers with the same hardware have the same delay,
so they stay in sync. A speaker with slower hardware sounds late.

To correct it, set that speaker's output latency to the extra delay. The
speaker then starts each piece of audio that much earlier. In the
[web UI](web-ui.md), open the speaker's **Settings** and enter the delay
in milliseconds. Through the API, send the delay in microseconds:

```sh
curl -X POST http://localhost:7701/api/admin \
	-d '{"SetOutputLatency":{"client":"<speaker id>","latency_us":12500}}'
```

The latency can be at most 500 ms. The server keeps it in
`<data-dir>/fleet.json`. Bounce does not measure the latency for you. To
find it, play the same source on two speakers, and raise the latency of
the one that sounds late until the echo goes away.
