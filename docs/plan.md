# Plan

The order to work in now that a Pi Zero 2 W can be provisioned, deployed
to and driven over USB. Each step names what "done" looks like. Details
get worked out when a step starts. Numbers in brackets are items in
[ROADMAP.md](../ROADMAP.md), which keeps the full descriptions.

## 1. Make one Pi a real speaker

1. **Refresh the roadmap.** Items 5–7 and the "No bounce service yet"
   limit in `provisioning/pi/README.md` predate the lab Pi's systemd unit.
   Done when both describe what exists today.
2. **The Pi client joins the host server.** Open the server's ports on the
   USB link in the host firewall (in `~/nixos`), or settle on the tunnel.
   Check mDNS discovery over Wi-Fi too. Done when `pi reboot-test` passes
   and the Pi shows up `online` in `/api/state` after every boot, with no
   manual step.
3. **Pick and wire the audio hardware.** Choose an I²S DAC HAT or a USB
   DAC, add its overlay or config to the image, and get `aplay` to play
   through it. Done when a fresh image plays a WAV with no HDMI attached.
4. **Sound card output on the Pi** [1]. Run `--output alsa` on the Pi
   against the test tone. Unplug the DAC for real and check the retry.
   Done when it plays for an hour without underruns, and a verify recipe
   covers it.
5. **Spotify end to end** [3]. Play from a real account to the Pi. Done
   when a track plays and pause, skip and volume work from the phone.
   Done on the laptop. The phone paired with a fresh Soloist source,
   played, paused, resumed and moved the volume, and after a restart with
   the pairing port closed it still played. Still open: a deliberate skip
   from the phone, and the same on a Pi.

## 2. Make two Pis play in sync

6. **A second lab Pi.** Give each image its own MAC pair and subnet, or
   drive the second one over Wi-Fi only. Done when `pi` can target either
   Pi by name.
7. **Measure sync on hardware** [4]. Record both outputs with one
   microphone or a loopback capture and measure the offset over minutes.
   Done when there is a number, and the playout delay and
   `client-core/src/player/drift.rs` are tuned to it.
8. **Output latency per speaker** [2, 10]. The admin API and the web UI
   set it. Still to do: decide whether to measure it automatically. Done
   when two different sound cards play in sync, which needs a second,
   different card.

## 3. Make it installable

9. **Server as a service** [6]. A systemd unit for the server, and a
   decision on where it runs at home. Done when the server survives a
   reboot of its host.
10. **Speaker image** [7]. Split the lab-only parts of
    `provisioning/pi/` (USB gadget, passwordless sudo) from what a speaker
    needs, and bake `bounce-client` into the speaker image. Done when a
    flashed card joins the server on first boot with no SSH.
11. **Pi setup guide** [7]. Write `docs/setup/raspberry-pi.md` from
    step 10. Done when someone else could follow it.

## 4. Make it usable day to day

12. **Speaker commands** [11]. `Identify` first, since it is how you find
    a speaker in a room. Then restart and reboot.
13. **Web UI** [9, 10]. Done. The server serves it at `/`. Every admin
    request except releases and commands has a control, and the verify
    skill drives each one in headless Chromium.

## 5. Make problems visible

14. **Client metrics** [12], read from `/proc`, `/sys` and `vcgencmd` on
    the Pi.
15. **Server metrics storage** [13].
16. **Health rules and alerts** [14, 15], shown in the web UI. Start with
    offline, throttled, undervoltage, weak Wi-Fi and underruns, which the
    lab Pi can trigger.

## 6. Make it maintainable without SSH

17. **Speaker updates** [16–19]. Server catalog, client updater with
    rollback, the release workflow and the docs. Prove a rollback on the
    lab Pi with a deliberately broken build.

## Later

- **Compression** [20], once enough Pis share 2.4 GHz Wi-Fi to need it.
- **ESP32 trial** [24, 25]. The roadmap put this before the Pi work, but
  the Pi path now works. Run it once the Pi system is complete, as a
  cheaper speaker option rather than a blocker.
- **Cleanup** [21–23] runs alongside every step. Each stub filled in
  removes a lint suppression, and each feature gets a verify recipe.
