---
name: pi-lab
description: Provision, check and drive a real Raspberry Pi plugged into this machine over USB (fixed link at 10.12.0.2, Wi-Fi fallback). Use when a task needs real Pi hardware, such as building or flashing an SD card image, checking that the Pi and its USB link are healthy, recovering a dead link, running commands on the Pi, or proving behavior the loopback verify skill cannot cover.
---

# Drive the lab Pi

The [verify skill](../verify/SKILL.md) runs bounce on loopback. This skill
covers the real hardware: a Raspberry Pi Zero 2 W attached to this machine
by one USB cable. The cable carries power and a network link with fixed
addresses. How the image, the link and the host profile work is in
[provisioning/pi/README.md](../../../provisioning/pi/README.md). Read its
"How it works" section before you change anything in `provisioning/pi/`.

All commands run from the repo root:

```sh
PI=provisioning/pi/bin/pi
```

| What | Value |
|---|---|
| Pi over USB | `noah@10.12.0.2`, key `~/.ssh/bounce_pi_ed25519` |
| Host side of the link | `10.12.0.1`, NetworkManager profile `pi-usb-link`, MAC `02:b0:00:00:00:01` |
| Wi-Fi fallback | The address `pi doctor` saved, shown by `$PI wifi-ip` |
| SSH host keys | `~/.cache/bounce/pi/known_hosts`, kept apart from `~/.ssh` |
| Evidence | `target/pi-lab/<timestamp>-<command>/`, newest at `target/pi-lab/latest` |

## Start every session with doctor

```sh
$PI doctor        # exit 0 and "verdict healthy", or a named failure
```

Read the failing line and apply the fix from this table, then run
`doctor` again. Never work around a failing check.

| Failing check | Do this |
|---|---|
| `host-iface` | Nothing is enumerated. Ask the human to check the cable is in the Pi's **USB** port, not `PWR IN`. On first boot, `$PI wait-link 300` first. |
| `host-profile`, `host-address` | The host is missing `pi-usb-link`. The fix is in `~/nixos` (`modules/networking/pi-usb-link.nix`) and needs a rebuild and switch with sudo, so ask the human. |
| `usb-ping`, `usb-ssh` (the Pi answers on Wi-Fi), `tx-watchdog` | `$PI recover-link` |
| `usb-ssh` reports a changed host key | The card was re-flashed. `$PI forget`. |
| `rootfs`, `gadget-unit`, `cmdline` | `$PI apply`, then `$PI reboot-test 1` |
| `cloud-init` not `done` | First boot is still running. `$PI wait-link 300`, then `doctor` again. If it stays `error`, read `$PI ssh 'sudo cloud-init status --long'`. |
| `wifi-ssh` also fails | The Pi is unreachable. Ask the human to power-cycle it by replugging the cable. |

## Run things on the Pi

```sh
$PI ssh 'uname -a'                   # one command, 30 s deadline
RSSH_TIMEOUT=600 $PI ssh 'long job'  # raise the deadline for slow work
$PI ssh --wifi 'cmd'                 # when USB is down
scp -i ~/.ssh/bounce_pi_ed25519 -o UserKnownHostsFile=~/.cache/bounce/pi/known_hosts FILE noah@10.12.0.2:
```

`sudo` on the Pi needs no password. The Pi has 415 MB of RAM and a
4-core Cortex-A53. Build on this machine and copy the results across.
Never compile Rust on the Pi.

## Put a client build on the Pi

```sh
$PI deploy        # cross-builds bounce-client, installs /usr/local/bin/bounce-client, checks it
```

It is idempotent, and it fails if the binary isn't aarch64 or the Pi can't
load it. `bounce-client` has no `--help`, so `UnknownFlag("--help")` from
the Pi means the binary started. `deploy` also enables
`bounce-client.service` and restarts it on a new binary. The service
finds a `bounce-server` on this host over mDNS, on USB or Wi-Fi. Start the
server with its default ports (7700, 7701). Either link can carry the
session, depending on boot timing, and `reboot-test` names the one each
cycle used. Stop the service before you run a client by hand. Without
an HDMI display attached, `--output alsa` fails to open the card (`Unknown
error 524`), as `aplay` does. Details are in the README's "Deploy
bounce-client".

## Prove a change survives reboots

```sh
$PI reboot-test 3     # exit 0 only if every cycle passes
```

Each cycle reboots the Pi and waits up to 240 s for a new `boot_id` over
USB. It then moves 20 MB each way, pings 10 times and counts host TX
timeouts. If a server answers at `$BOUNCE_API` (default
`http://127.0.0.1:7701`), it also waits for the Pi to show up `online`.
A healthy cycle comes back in about 55 s, moves 20 MB in about 1.1 s,
and has the client online at about 59 s. Run this after any change to the Pi's boot, network or
`rootfs/` files.

```sh
$PI wifi-test         # exit 0 only if the client joins over Wi-Fi alone
```

It takes the Pi's USB link down, waits up to 60 s for a session with a
non-USB server address, then restores USB. A timer on the Pi restores USB
within 180 s if the test dies. Run it after any change to discovery or the
host firewall.

## Provision a new or re-flashed card

The human has to do two things: run `flash-sd` with sudo, and move the
card. Do everything else.

1. Build the image. This needs no root, and the Wi-Fi password comes from
   NetworkManager, so you never handle it:
   ```sh
   provisioning/pi/bin/build-image --wifi-from-nm mimos [--hostname bounce-piN]
   ```
2. Ask the human to put the card in a USB reader. Then name the target
   with a dry run and show them the output:
   ```sh
   provisioning/pi/bin/flash-sd target/pi-image/<host>.img --dry-run
   ```
3. Ask the human to run the printed command:
   `sudo provisioning/pi/bin/flash-sd target/pi-image/<host>.img`.
   Then ask them to move the card to the Pi and plug in the USB data port.
4. Bring it up and prove it:
   ```sh
   $PI forget && $PI wait-link 300 && $PI doctor && $PI reboot-test 2
   ```

## Rules

- **Never write to a block device yourself, or work around `flash-sd`'s
  checks.** On this laptop, `/dev/sda` is the system disk, not a card.
- **Never print, log or commit the Wi-Fi password.** Use
  `--wifi-from-nm`. A built image holds the password, so delete it if
  `flash-sd` didn't.
- **Keep the Pi and the repo in step.** Change the Pi's configuration by
  editing `provisioning/pi/` and running `$PI apply`. Never hand-edit
  files on the Pi. `doctor` flags drift in the files under `rootfs/`.
- **Keep the addressing fixed.** The MACs and the `10.12.0.0/24` link
  appear in `rootfs/`, `cloud-init/network-config`, `bin/pi` and the
  host's NixOS profile. Change all of them together, or none.
- **Report what a lab run covers.** One Pi on USB isn't a house. It has
  HDMI audio only, so there's no DAC timing or speaker sound without a DAC
  HAT or USB DAC. Its session runs over a lossless 0.4 ms USB link or
  over Wi-Fi. Check which in the client's `discovered server` log line.
  Say this whenever it bears on a claim.
