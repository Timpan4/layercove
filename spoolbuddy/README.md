# SpoolBuddy hardware setup

SpoolBuddy is a Raspberry Pi station with a PN5180 NFC reader and a NAU7802 scale. It reads filament tags and spool weight and reports them to LayerCove. Pi 4 and Pi 5 are supported.

## Install

Use a dedicated Pi. The installer configures SPI and I2C, upgrades packages, removes unused desktop services, enables automatic kiosk login and offers to reboot. Both modes run the Python 3.10+ hardware daemon as `spoolbuddy.service`.

```bash
curl -fsSL https://raw.githubusercontent.com/Timpan4/layercove/main/spoolbuddy/install/install.sh -o install.sh
chmod +x install.sh
```

The downloaded installer defaults to `https://github.com/Timpan4/layercove.git` on `main`. Use `--repo` and `--ref` to select another source. The checkout defaults to `/opt/bambuddy`. Both install modes save the selected `--path` in `/usr/local/bin/spoolbuddy-update-checkout`. Existing stations need the updated installer before the next remote code update. Run `./install.sh --help` for all options.

### Connect to a remote LayerCove server

For each station, create a separate key named `spoolbuddy-kiosk` with only read-status and inventory permissions under **Settings → API Keys** on your server. Use the retained `--bambuddy-url` option for its LayerCove URL and enter the key at the hidden prompt.

```bash
sudo ./install.sh --mode spoolbuddy --bambuddy-url http://192.168.1.100:8000
```

This mode needs no container runtime on the Pi. For unattended installs, supply `--api-key` and `--yes`. Command-line arguments may be visible to other users or recorded in shell history.

### Run LayerCove on the Pi

Full mode requires 64-bit Raspberry Pi OS (arm64). Back up existing data, configuration and keys before upgrading. Review [the update guide](../UPDATING.md) first, especially for older databases named `bambuddy.db` or `bambutrack.db`.

```bash
sudo ./install.sh --mode full --port 8000
```

The installer pulls `ghcr.io/timpan4/layercove:latest` with Podman. Set `--image` to an arm64 tag or digest to pin a release. The image includes the Rust service, web app and viewer. The existing `bambuddy.service` unit manages the container using host networking. After reboot, open `http://<pi-address>:8000` on your trusted LAN and configure authentication in Settings. Check readiness with `curl -fsS http://localhost:8000/ready` on the Pi.

The container uses the existing `bambuddy` account's UID and GID. Host data, logs and the optional server `.env` live under `/var/lib/layercove-spoolbuddy`, outside the writable checkout. The container still sees data at both `/data` and the original absolute path. Keep the same `--path` when upgrading so stored archive paths continue to work.

The installer runs `/app/layercove-rs kiosk-bootstrap` once for a restricted local key. It saves the key in `spoolbuddy/.env` with mode `0640`. The launcher reads that file each time it starts. Reinstalling reuses the saved local key. If it is lost or revoked, rerun full mode with `--rotate-kiosk-key` to replace it. To update the server, rerun full mode with your chosen image and port, then reboot. Use `sudo journalctl -u bambuddy -u spoolbuddy -f` to inspect both services.

### Upgrade an existing station

**Station identity.** The daemon needs its own credential even when browser authentication is off. First registration binds a new device ID to one eligible key. Existing device IDs require an administrator to verify the physical station, its configured device ID and the numeric ID of its dedicated key in Settings. On the server, use the same database configuration as the running service and run the following command with those IDs.

```bash
layercove-rs kiosk-bind --device-id NAME --key-id NUMBER
```

This keeps the station record, calibration and user logins. If stations shared a key, issue a separate key for each, update each station's local configuration privately and bind each ID separately. Verify a successful heartbeat before retiring any old key. Use the same command after replacing a remote key.

**Full-mode storage.** The installer stops before making changes if it finds `data`, `logs` or a top-level `.env` in the old checkout. It never imports those paths automatically. Schedule downtime, stop the writers and companion, and take a verified offline backup including database sidecars, archives, logs, configuration and encryption keys. Check ownership and contents against a trusted backup. Reject symbolic links, unexpected mounts, hard-linked files and special files. Resolve discrepancies before continuing.

Create `/var/lib/layercove-spoolbuddy` as root, owned by root with mode `0755`. Restore verified copies into `data/` and `logs/` owned by `bambuddy` with directory mode `0750`. Recreate the server `.env` as a root-owned regular file with mode `0600`, preserving database and encryption settings. Keep the original state in a protected backup outside the checkout and leave the station's separate `spoolbuddy/.env` in place. Rerun full mode with the original checkout path. Verify database identity, archives, calibration and heartbeat before ending downtime. If verification fails, stop the new service and restore the original deployment and backup together.

### Reconcile interrupted Spoolman accounting

LayerCove resumes unsent debits after restart. If a request may already have reached Spoolman, it keeps the batch under `spoolman.finish.*` in the server's `app_metadata` table. An administrator can inspect a read-only copy and compare the printer, archive, completion time, spool ID and grams with Spoolman's records. A `confirmed` entry succeeded. An `uncertain` entry requires independent verification before any manual adjustment. Never replay the whole batch. A changed Spoolman URL pauses outstanding work for the previous target.

The sections below cover wiring and manual setup. Run the commands from the repository checkout root.

## PN5180 NFC reader (SPI)

### Wiring

| PN5180 pin | Raspberry Pi pin | GPIO | Wire color |
|---|---|---|---|
| 3V3 | Pin 1 | — | Red |
| 5V | Pin 2 | — | Red |
| GND | Pin 20 | — | Black |
| SCK | Pin 23 | GPIO11 | Yellow |
| MISO | Pin 21 | GPIO9 | Blue |
| MOSI | Pin 19 | GPIO10 | Green |
| NSS (CS) | Pin 16 | GPIO23 | Orange |
| BUSY | Pin 22 | GPIO25 | White |
| RST | Pin 18 | GPIO24 | Brown |

> **Power:** 3V3 powers the IC and 5V powers the antenna booster, which extends read range. Connect both. Connecting 5V to the 3V3 pin destroys the reader.

> **Chip select:** NSS is wired to GPIO23 and driven manually, because the kernel SPI driver's automatic CE0 timing does not meet the PN5180's 5 µs setup and 100 µs hold requirements. The daemon asks the driver to disable CE0 toggling and tolerates the Pi 5 RP1 driver rejecting that request.

Solder all wires. Wago connectors and breadboard jumpers cause RF field flicker and intermittent SPI errors with the PN5180.

The daemon reads `SPOOLBUDDY_NFC_NSS_PIN`, `SPOOLBUDDY_NFC_BUSY_PIN`, `SPOOLBUDDY_NFC_RST_PIN`, `SPOOLBUDDY_NFC_SPI_BUS`, `SPOOLBUDDY_NFC_SPI_DEVICE`, and `SPOOLBUDDY_NFC_SPI_SPEED_HZ` if you wire it differently. Defaults match the table above, SPI bus 0 device 0, at 500 kHz in SPI mode 0. Higher speeds cause communication errors.

## NAU7802 scale (I2C)

### Wiring

| NAU7802 pin | Raspberry Pi pin | GPIO | Wire color |
|---|---|---|---|
| VCC | Pin 1 | — | Red |
| SDA | Pin 3 | GPIO2 | Yellow |
| SCL | Pin 5 | GPIO3 | White |
| GND | Pin 30 | — | Black |

The scale uses I2C bus 1 (GPIO2/GPIO3).

## Manual setup

### 1. Enable SPI and I2C

```bash
sudo raspi-config
# Interface Options -> SPI -> Enable
# Interface Options -> I2C -> Enable
```

### 2. Configure `/boot/firmware/config.txt`

Add these lines under `[all]`:

```
# SpoolBuddy: I2C bus 1 for the NAU7802 scale (GPIO2/GPIO3)
dtparam=i2c_arm=on

# SpoolBuddy: disable SPI auto chip select (manual CS on GPIO23 for the PN5180)
dtoverlay=spi0-0cs
```

Reboot, then check the devices:

```bash
sudo reboot
ls /dev/spidev0.*     # expect /dev/spidev0.0
ls /dev/i2c-1
sudo i2cdetect -y 1   # expect 0x2a (NAU7802)
```

### 3. Install packages

```bash
sudo apt install python3-spidev python3-libgpiod gpiod libgpiod3 i2c-tools
python3 -m venv --system-site-packages spoolbuddy/venv
spoolbuddy/venv/bin/pip install spidev gpiod smbus2
```

Raspberry Pi OS blocks system-wide `pip install`, so the Python packages go into a virtual environment, as the installer does. The `gpiod` Python package provides GPIO access on both Pi 4 and Pi 5. The `gpiod` apt package adds command-line GPIO tools for debugging.

### 4. Check the NFC reader

```bash
sudo spoolbuddy/venv/bin/python spoolbuddy/scripts/pn5180_diag.py
```

The output includes the product version (for example `v4.0`), firmware version, a register dump, and `Diagnostics complete`.

### 5. Read a tag

```bash
sudo spoolbuddy/venv/bin/python spoolbuddy/scripts/read_tag.py
```

| Tag type | SAK | Use |
|---|---|---|
| MIFARE Classic 1K | `0x08` | Bambu Lab filament tags |
| MIFARE Classic 4K | `0x18` | Bambu Lab filament tags |
| NTAG 213/215/216 | `0x00` / `0x04` | SpoolEase, OpenPrintTag |

### 6. Check the scale

```bash
sudo spoolbuddy/venv/bin/python spoolbuddy/scripts/scale_diag.py
```

The script reads 10 samples at 10 SPS and prints raw ADC values, the average, and the spread. Idle readings are typically around 500k with a spread under 20k.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| SPI reads return all zeros | SPI disabled | Enable SPI in `raspi-config` and reboot |
| `GENERAL_ERROR` on `SEND_DATA` | Automatic CS timing too fast | Use manual CS on GPIO23 with the `spi0-0cs` overlay |
| `BUSY timeout` | Wiring fault or RST not connected | Check the RST and BUSY connections |
| RF field flickers on and off | Loose power wires | Solder all connections |
| `No tag found` with a tag present | Wrong protocol setup | Use ISO 14443A config (`0x00, 0x80`) and call `setTransceiveMode()` before every `SEND_DATA` |
| Auth failed for block N | Wrong key derivation | HKDF must use the context `"RFID-A\0"` (7 bytes including the null terminator) |
| `EBUSY` requesting GPIO8 | Kernel SPI driver owns CE0 | Wire NSS to GPIO23 |
