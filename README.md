# rudmx-artnet

A small desktop app that bridges Art-Net DMX data to one or more [uDMX](https://www.anyma.ch/research/udmx/) (and clones) USB dongles.

[rudmx-artnet.webm](https://github.com/user-attachments/assets/cda323f6-2e75-4700-89a1-8b628870e36c)


## What it does

Listens for Art-Net packets on UDP port 6454 and forwards the DMX channel data to whichever uDMX dongle you've mapped to that universe. You can map multiple universes to different dongles, and the mappings are saved between sessions.

The channel display can be switched to RGB pixel mode for visualising LED strips. The universe display panel can be collapsed to a slim window when you only need the config side. A log strip at the bottom can be expanded to inspect forwarding activity and USB errors.

## Requirements

- A uDMX USB dongle (VID `0x16C0`, PID `0x05DC`)
- Linux: `nusb` talks directly to the USB device, so you need a udev rule to grant access without root:

```
SUBSYSTEM=="usb", ATTR{idVendor}=="16c0", ATTR{idProduct}=="05dc", MODE="0666"
```

Save to `/etc/udev/rules.d/99-udmx.rules` and reload:

```
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Building

```
cargo build --release
```

The binary ends up at `target/release/rudmx-artnet`.

## Usage

Just run it. The UI has three areas:

- **Config panel** (left): lists connected dongles by serial and port path, add/remove universe-to-dongle mappings. Dongles can be hot-plugged; click **Refresh** or wait for the hotplug watcher to pick them up automatically.
- **Universe display** (centre): inspect live DMX channel values for any received universe. Enable **RGB pixels** and set a start channel to preview LED colours visually. Click the `<`/`>` strip on the right edge to collapse this panel to a slim window.
- **Log strip** (bottom): click the `^` arrow to expand a scrollable log of packet forwarding and USB errors.

Mappings are stored at `~/.config/rudmx-artnet/config.json`.
