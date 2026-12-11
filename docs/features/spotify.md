# Spotify Connect

The Spotify source is being rebuilt on Soloist. The server cannot cast
from the Spotify app until that work lands. `--source spotify:<name>` fails
at startup with an error that says so.

## Use the test tone

The test tone source plays a 440 Hz tone with a click once per second. Use
it to check speakers and sync without a phone or a Spotify account. It is
the default source:

```sh
bounce-server --source test-tone
```
