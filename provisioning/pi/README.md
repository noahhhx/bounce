# Raspberry Pi lab provisioning

This directory turns a stock Raspberry Pi OS image into a lab Pi that an
agent or a developer can drive without help. The Pi needs one USB cable to
the dev machine. That cable powers it and carries a network link with fixed
addresses. Wi-Fi is the fallback path. Everything here is for development
and testing. The guide for building a speaker is
[docs/setup/raspberry-pi.md](../../docs/setup/raspberry-pi.md).

Agents should follow the runbook in
[.claude/skills/pi-lab/SKILL.md](../../.claude/skills/pi-lab/SKILL.md).

## Layout

| Path | What it is |
|---|---|
| `release.env` | The pinned Raspberry Pi OS Lite (64-bit) release and its SHA-256 |
| `cloud-init/user-data` | First-boot setup: hostname, user, SSH key, files, services |
| `cloud-init/network-config` | Netplan v2 config: the static USB link and the Wi-Fi |
| `boot/config.txt.append` | Lines added to `config.txt`: gadget mode and the UART |
| `rootfs/` | Files installed on the Pi, as their final paths. `build-image` embeds them in `user-data`, `pi apply` installs them on a running Pi, and `pi doctor` checks the Pi against them. |
| `bin/build-image` | Builds a ready-to-flash image as the normal user |
| `bin/flash-sd` | Writes the image to an SD card. This is the only step that needs root. |
| `bin/pi` | Drives a connected Pi: `ssh`, `doctor`, `apply`, `deploy`, `recover-link`, `reboot-test`, `wifi-test` |

The scripts need `curl`, `jq`, `yq` (yq-go), `mtools`, `cloud-init`,
`netplan` and `xz`. The devenv shell provides all of them. Outside it, run
`devenv shell -- provisioning/pi/bin/<script>`.

## How it works

```mermaid
flowchart LR
  subgraph host [Dev machine]
    nm["NetworkManager profile pi-usb-link<br/>10.12.0.1/24, MAC 02:b0:00:00:00:01"]
  end
  subgraph pi [Pi Zero 2 W]
    g["g_ether gadget, usb0<br/>10.12.0.2/24, MAC 02:b0:00:00:00:02"]
    w["wlan0, DHCP on the home Wi-Fi"]
  end
  nm <-- "USB data port: power + CDC Ethernet" --> g
  host <-. "LAN fallback" .-> w
```

### The image

`build-image` downloads the pinned release to
`~/.cache/bounce/raspios/` and checks it against the SHA-256 in
`release.env`. It decompresses the image into
`target/pi-image/<hostname>.img` with mode 600, then patches the boot
partition in place with mtools. It never mounts anything and never needs
root. It writes four files:

- `user-data`, with the hostname, the SSH key and every file under
  `rootfs/` as `write_files`.
- `network-config`, with the Wi-Fi access point.
- `config.txt`, with `boot/config.txt.append` added.
- An empty `ssh` file.

Raspberry Pi OS (Trixie and later) runs cloud-init on first boot from the
boot partition, so these files are the whole setup. `cmdline.txt` stays
stock.

Before writing, `build-image` validates `user-data` with
`cloud-init schema` and `network-config` with netplan's parser. Raspberry
Pi OS hands `network-config` to netplan unchanged. cloud-init's own network
schema rejects the `wifis` key, so it can't be used as the check.

Secrets:

- The Wi-Fi password never goes through the command line, the repo or
  shell history. `--wifi-from-nm <connection>` reads it from the host's
  NetworkManager. `--wifi-ssid` reads it from `$BOUNCE_WIFI_PSK` or a
  hidden prompt.
- The rendered files live in a tmpfs directory that is deleted on exit.
- The only lasting copy is in the image itself. `flash-sd` deletes the
  image after a verified write, unless you pass `--keep`.

### First boot

The image creates user `noah`:

- SSH key login only. The password is locked and password SSH is off.
- Passwordless sudo, so the tools can run admin commands unattended.
- Default key `~/.ssh/bounce_pi_ed25519`, made with
  `ssh-keygen -t ed25519 -N '' -f ~/.ssh/bounce_pi_ed25519`. It has no
  passphrase so agents can connect unattended. Anyone who can read your
  home directory can log in to the lab Pis.

cloud-init writes the `rootfs/` files, applies the netplan config
through NetworkManager, enables SSH and starts `bounce-usb-gadget.service`.
It also creates the `bounce` system user and enables
`bounce-client.service` (see [The bounce service](#the-bounce-service)).
The first boot takes 2 to 3 minutes, including a reboot to grow the root
filesystem. Later boots bring the USB link up about 55 s after power-on.

### The USB link, and the two traps it avoids

`dtoverlay=dwc2,dr_mode=peripheral` puts the Zero 2 W's data port in
device mode. The legacy `g_ether` gadget then presents CDC Ethernet (and
RNDIS) to the host. `bounce-g_ether.conf` pins both MACs, so the host can
recognise the Pi on every boot and on any USB port.

1. **NetworkManager ignores USB gadget interfaces.** Its stock
   `85-nm-unmanaged.rules` marks every gadget `NM_UNMANAGED=1`, so the
   netplan profile for `usb0` exists but is never applied.
   `86-bounce-usb-gadget-managed.rules` re-enables management for this
   MAC only.
2. **Enumerating before `usb0` is up wedges the host.** If `g_ether` loads
   early, through `modules-load=` in `cmdline.txt`, the host enumerates it
   at about 12 s, but NetworkManager raises `usb0` only at about 40 s. The
   host sends into the gap, and its `cdc_ether` TX queue jams until the
   device is re-enumerated. The kernel logs `NETDEV WATCHDOG ... transmit
   queue 0 timed out`. `bounce-usb-gadget.service` therefore loads
   `g_ether` only after `NetworkManager.service`.

The Pi's stock `rpi-usb-gadget-ics.service` stays disabled. It would share
the Pi's connection with the host and offer itself as a default route.

### The host side

The host needs a NetworkManager profile that does all of these:

- matches MAC `02:b0:00:00:00:01`;
- sets a static `10.12.0.1/24`;
- never becomes the default route;
- ignores DNS from the link;
- sets IPv6 to link-local only.

Nothing runs DHCP on the link. Without the profile, NetworkManager's
default "Wired connection" asks for DHCP, fails after 45 s, tears the
interface down and starts again, in a loop.

On noah's NixOS machine this is the `pi-usb-link` aspect in
`~/nixos/modules/networking/pi-usb-link.nix`, which the `framework` host
imports. On any other NetworkManager host, run once:

```sh
nmcli connection add type ethernet con-name pi-usb-link \
  ethernet.mac-address 02:b0:00:00:00:01 \
  ipv4.method manual ipv4.addresses 10.12.0.1/24 ipv4.never-default yes ipv4.ignore-auto-dns yes \
  ipv6.method link-local connection.autoconnect-priority 100
```

The host firewall still applies to traffic from the Pi. A `bounce-server`
on the host needs mDNS (UDP 5353) and its ports (TCP 7700 and 7701) open
on this interface. The NixOS aspect renames the interface to `piusb0` and
adds it to `networking.firewall.trustedInterfaces`. Elsewhere, open those
ports on the interface yourself.

Over Wi-Fi, the Pi needs UDP 5353 and TCP 7700 open on the host's LAN
interfaces. The NixOS `bounce` aspect opens both on every interface,
because the LAN can arrive over a USB Ethernet adapter with an unstable
name. It leaves TCP 7701 closed, since the HTTP API controls the whole
system and has no authentication. `pi wifi-test` checks this path.

## Provision a Pi

1. **Build** as the normal user:
   ```sh
   provisioning/pi/bin/build-image --wifi-from-nm mimos           # or --wifi-ssid NAME, or --no-wifi
   provisioning/pi/bin/build-image --hostname bounce-pi2 --wifi-from-nm mimos
   ```
2. **Flash.** Put the card in a USB reader and check the target first:
   ```sh
   provisioning/pi/bin/flash-sd target/pi-image/bounce-pi1.img --dry-run
   sudo provisioning/pi/bin/flash-sd target/pi-image/bounce-pi1.img
   ```
   `flash-sd` writes only to a whole disk that meets all of these:
   - removable;
   - on USB;
   - 256 GiB or smaller;
   - with no partition mounted outside `/run/media`, `/media` or `/mnt`.

   Without `--device`, it needs exactly one such disk. It asks for
   confirmation, reads the card back to verify the write, then deletes the
   image.
3. **Boot.** Put the card in the Pi and connect the Pi's **USB** data port,
   not `PWR IN`, to the host.
4. **Verify:**
   ```sh
   provisioning/pi/bin/pi forget           # only after re-flashing: new host keys
   provisioning/pi/bin/pi wait-link 300    # first boot is slower
   provisioning/pi/bin/pi doctor
   provisioning/pi/bin/pi reboot-test 3
   ```

## Verify a lab Pi

`pi doctor` prints one line per check and exits 1 if any check fails. Its
output is saved to `target/pi-lab/<timestamp>-doctor/`, and
`target/pi-lab/latest` points at the newest run.

| Check | Healthy means |
|---|---|
| `host-iface`, `host-profile`, `host-address` | The interface with MAC `02:b0:00:00:00:01` exists and `pi-usb-link` gives it `10.12.0.1/24` |
| `host-route` | The default route does not go through the Pi |
| `tx-watchdog` | No `NETDEV WATCHDOG` on that interface since it last enumerated |
| `usb-ping`, `usb-ssh` | `10.12.0.2` answers, and key login works |
| `cloud-init` | First-boot setup finished (`done`) |
| `gadget-unit`, `cmdline` | `bounce-usb-gadget.service` is enabled and active, and `cmdline.txt` doesn't load `g_ether` |
| `client-unit` | `bounce-client.service` is active. With no binary deployed yet, this is info, not a failure. |
| `pi-usb0` | NetworkManager has `usb0` connected with `10.12.0.2/24` |
| `rootfs` | Each file under `rootfs/` matches the Pi's copy byte for byte |
| `power` | `vcgencmd get_throttled` is `0x0` (a warning otherwise) |
| `wifi` | `wlan0` has an address. It's saved to `~/.cache/bounce/pi/wifi-ip` for `recover-link`. |

If the USB link is down, `doctor` collects the Pi-side facts over Wi-Fi
instead and says so.

`pi reboot-test N` reboots the Pi N times. Each cycle passes only if all
of these hold:

- a new `boot_id` answers over USB within 240 s;
- 20 MB transfers in both directions;
- 10 pings lose nothing;
- the host logs no TX timeouts;
- if a `bounce-server` answers at `$BOUNCE_API` (default
  `http://127.0.0.1:7701`), the client logs `handshake accepted` this boot
  and `/api/state` lists the Pi `online`, within 60 s of the link. With no
  server, the test says so and skips this check.

Results go to `target/pi-lab/<timestamp>-reboot-test/`. Each cycle also
names the server address the client's session uses.

`pi wifi-test` proves the client joins over Wi-Fi alone. It needs a
`bounce-server` at `$BOUNCE_API`. It takes the Pi's USB profile down,
restarts the client, and passes if the client has a session with a
non-USB address and `/api/state` lists the Pi `online` within 60 s. It
then brings USB back and restarts the client. A timer on the Pi brings USB
back after 180 s even if the test dies midway. Results go to
`target/pi-lab/<timestamp>-wifi-test/`, with the client's log.

Results measured on 2026-11-13, with a Zero 2 W on the Framework 13's USB-C
port:
- The link is back about 54 s after a reboot.
- 20 MB moves in about 1.1 s each way.
- Ping round trips are about 0.4 ms.
- Five reboots passed with no TX timeouts: three run by hand and two by
  `reboot-test`.

## Deploy bounce-client

```sh
provisioning/pi/bin/pi deploy             # build for aarch64, install, check
provisioning/pi/bin/pi deploy path/to/bounce-client   # install a binary you built
```

`deploy` builds `bounce-client` for `aarch64-unknown-linux-gnu`, refuses
anything that isn't an aarch64 binary using `/lib/ld-linux-aarch64.so.1`,
and installs it at `/usr/local/bin/bounce-client`. It copies to a temporary
file, then renames it into place, so a running client is never half
replaced. A Pi that already has the same SHA-256 is left alone. It enables
`bounce-client.service`, and restarts it when the binary changed. It then
runs `sha256sum`, `file`, `ldd` and `bounce-client --help` on the Pi and
fails if a library is missing. Evidence goes to
`target/pi-lab/<timestamp>-deploy/`.

The build is a dynamically linked glibc binary:

- The cross compiler and a cross `alsa-lib` come from nixpkgs (see
  `devenv.nix` and `.cargo/config.toml`). nixpkgs' glibc (2.42) is newer
  than Trixie's (2.41), but the client only needs symbols up to
  `GLIBC_2.34`, so it runs against the Pi's own libraries.
- The ELF interpreter is `/lib/ld-linux-aarch64.so.1` and there is no
  `RUNPATH`. A stock link would point both into `/nix/store`.
- It links the system `libasound.so.2` (`libasound2t64` on the Pi), so ALSA
  finds the Pi's configuration under `/usr/share/alsa`.
- `rustc` links through `lld` by default, and the nix linker wrapper adds a
  `RUNPATH` to it. `.cargo/config.toml` selects GNU `ld` with
  `-fuse-ld=bfd` and `devenv.nix` runs it through an `aarch64-cc` wrapper
  script for that reason. Keep both.
- The build supports the Zero 2 W only. The Zero W (armv6) is not covered.

`bounce-client` has no `--help`, so `bounce-client --help` printing
`bounce-client: UnknownFlag("--help")` is what a healthy start looks like.
A broken build prints a loader error such as `GLIBC_2.43 not found`.

### The bounce service

`rootfs/etc/systemd/system/bounce-client.service` runs
`/usr/local/bin/bounce-client` at boot with no flags:

- It runs as the `bounce` system user (from `rootfs/etc/sysusers.d/bounce.conf`)
  with the `audio` group, and keeps its state in `/var/lib/bounce`.
- It plays through ALSA and finds the server over mDNS, the client's
  defaults.
- It waits for `network-online.target` and restarts 2 s after any exit.
- `ConditionPathExists` skips it until `pi deploy` has installed the
  binary, so a fresh image boots cleanly without one.

Follow it with `pi ssh journalctl -u bounce-client -f`.

To join a server on this host, run it with its defaults (it listens on
`0.0.0.0:7700` and advertises over mDNS):

```sh
cargo run -p bounce-server -- --data-dir target/pi-lab/server --source test-tone
```

The service discovers it over mDNS. It gathers answers for 500 ms
after the first one, then takes the lowest IPv4 address offered. On this
host that is `10.12.0.1` when the USB answer is among them. After a
reboot, the client often looks before the host has re-enumerated the USB
gadget. In one cycle the host registered `piusb0` 11 s after the client
chose. The session then runs over Wi-Fi until the client next
reconnects. In 3 cycles on 2026-11-28, one session used USB and two used
Wi-Fi. The client was online 58 to 63 s after each reboot. If the link drops, the client keeps
retrying discovery and rejoins once the link is back.

To run a client by hand with other flags, stop the service first with
`sudo systemctl stop bounce-client`.

## Fix things

| Symptom | Fix |
|---|---|
| `doctor` fails `rootfs`, `gadget-unit` or `cmdline` | `pi apply`, then `pi reboot-test 1`. `apply` installs `rootfs/`, strips `g_ether` from `cmdline.txt` and enables the unit, over USB or Wi-Fi. |
| `usb-ping` fails, or `tx-watchdog` counts timeouts | `pi recover-link`. It reloads `g_ether` over Wi-Fi, so the host re-enumerates a fresh device. |
| `REMOTE HOST IDENTIFICATION HAS CHANGED` | The card was re-flashed. Run `pi forget`. Host keys live in `~/.cache/bounce/pi/known_hosts`, not `~/.ssh`. |
| No interface with MAC `02:b0:00:00:00:01` | Check that the cable is in the **USB** port and carries data. On first boot, wait up to 3 minutes. |
| The host side reports `connecting (getting IP configuration)` | The `pi-usb-link` profile is missing. See [The host side](#the-host-side). |

## Limits

- **One USB-attached Pi at a time.** Every image uses the same MACs and
  `10.12.0.2`. A second Pi works over Wi-Fi, or needs its own MAC pair,
  subnet and host profile.
- **Audio is HDMI only.** The Zero 2 W has no analog output, so a speaker
  needs an I²S DAC HAT or a USB DAC.
- **The image has no `bounce-client` binary.** The image ships the
  service, but the binary arrives only with `pi deploy`.
- **Wi-Fi needs the host firewall open.** A host that drops UDP 5353 on
  its LAN interfaces drops the Pi's mDNS queries. The client then logs
  `no _bounce._tcp.local. answered within 5s` until USB returns, and
  `pi wifi-test` fails. Multicast does cross the home Wi-Fi: the Pi
  receives the host's own announcements (2026-11-28).
- **No sound without a sink.** With no HDMI display attached, opening the
  ALSA device fails with `Unknown error 524`, for `aplay` as well.
- **Fixed defaults.** The user is always `noah` and the timezone
  `Europe/London`. Edit `cloud-init/user-data` to change those.
- **Release updates are manual.** Move to a newer Raspberry Pi OS by
  changing all three values in `release.env`, then re-run the provisioning
  steps and `pi reboot-test`.
