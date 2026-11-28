# Web UI

The server serves the control page at `/` on its HTTP address. A user
sees every speaker and zone, creates and deletes zones, moves speakers,
picks what each zone plays, sets zone and source volume, renames zones
and speakers, sets a speaker's output latency, reads its logs, and forgets
an offline speaker. The page polls `/api/state` every second and sends
each change as one `POST /api/admin`.

## Sub-features

- `web-serve` serves `index.html`, the JS and the wasm (as `application/wasm`), and 404s unknown `/api/` paths and paths that escape `--web-dir`.
- `web-list` lists online speakers, zones, and sources, and the `N of M speakers online` status.
- `web-zone-create`, `web-zone-rename`, `web-zone-delete` drive `UpsertZone` and `DeleteZone`.
- `web-move`, `web-route`, `web-volume` drive `MoveClient`, `RouteZone`, `SetZoneVolume` and `SetSourceVolume`.
- `web-speaker-rename`, `web-latency`, `web-logs`, `web-forget` drive `RenameClient`, `SetOutputLatency`, `/api/logs` and `ForgetClient`.
- `web-layout` has no sideways scroll at 390 px and renders in dark mode.

## How to get to it (user POV)

- Open `http://<server>:7701/` in a browser.
- Every control on the page. See `docs/features/web-ui.md` for the list.

## Driving it with bounce-local

Preconditions:

- `$B up --clients 3` from the devenv shell, which also runs
  `trunk build` into `web/dist` and passes `--web-dir`. Then
  `$B wait '[.clients[] | select(.online)] | length == 3'`.
- Nix can build `python3.withPackages (p: [p.playwright])` and
  `playwright-driver.browsers`. The first run downloads them.

- **Serve.** Source `target/verify/current/run.env`, then
  `curl -s -o /dev/null -w '%{http_code} %{content_type}' http://$HTTP/`
  prints `200 text/html; charset=utf-8`. The wasm named in `index.html`
  returns `application/wasm`. `/api/nope` and `/../etc/passwd` return 404.
- **Every control.** Run `.claude/skills/verify/bin/web-ui`. It drives
  each action through the page in headless Chromium and waits for
  `/api/state` to show its result. It prints one `ok` line per step and
  exits non-zero on the first failure. It stops client 3 itself, to
  forget it.
- **Audio.** Afterwards, `$B peak` on a Kitchen speaker's newest WAV
  prints 7864, which is full scale at 24% (source 80 × zone 30).
- **Proof.** `evidence/web/steps.log` and the screenshots
  `evidence/web/*.png`, plus `api.log` and the `peak` output. Look at the
  screenshots, since the script checks state, not appearance.

## Gotchas

- The page needs its first poll before rows exist. Wait for
  `li.speaker` to appear after every `goto` or `reload` before
  looking a row up.
- Local clients share one hostname, so the script renames them
  `Speaker 1` to `Speaker 3` first and finds rows by name.
- A range input only fires `input` from `fill`, which is what the page
  listens to. Text and number inputs commit on `change`, so press Enter
  after `fill`.
- The script leaves the run with client 3 forgotten and stopped. Start a
  fresh run before other recipes.
- `doctor` reports the build as stale when anything in `web/` or `common/`
  is newer than `web/dist/index.html`.
