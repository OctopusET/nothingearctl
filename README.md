# nothingearctl

> [!NOTE]
> This is slop coded.

Linux controller for Nothing Ear earbuds.

Supported devices:

- Nothing Ear (2)
- Nothing Ear (3)

This is based on [ear2ctl](https://gitlab.com/bharadwaj-raju/ear2ctl/) by Bharadwaj Raju, generalised to detect and drive more than one device. The Ear (3) speaks the same RFCOMM protocol as the Ear (2), so the command set is shared; device detection and frame handling were generalised, and every command was verified against a real Ear (3).

Tested on Ear (2) firmware 1.0.1.101 and Ear (3) firmware 1.0.1.67.

This is unofficial, not endorsed by Nothing. There is no warranty. Licensed as GPL v3.

[Technical details on how the protocol was reverse-engineered](https://bharadwaj-raju.github.io/posts/nothing-ear-2-on-linux/)

## Install

```sh
cargo install nothingearctl
```

Or build from source:

```sh
cargo install --path .
```

## Usage

```sh
nothingearctl info                       # device model, firmware, serial
nothingearctl anc                        # query noise-control mode
nothingearctl anc high                   # set ANC (high/mid/low/adaptive/transparency/off)
nothingearctl in-ear-detection on
nothingearctl low-latency-mode on
nothingearctl ear-tip-fit-test           # wear the earbuds while it runs
nothingearctl shortcuts                  # list pinch gestures
nothingearctl shortcuts left double-pinch skip-forward
```

The RFCOMM channel defaults to 15 (correct for all known devices). Override with `--channel <N>` if needed.

## Protocol

Commands are length-prefixed frames over RFCOMM:

```
55 60 01 | cmd | flags | len (u16 LE) | seq | payload… | crc (u16 LE)
```

The checksum is CRC-16/MODBUS over the whole frame; it is computed for every
command and verified on every response. See `frame()` and `read_frame()` in
`src/main.rs`.

## Adding a device

Nothing earbuds are matched by their Bluetooth OUI (first three MAC bytes) in `KNOWN_DEVICES` in `src/main.rs`. To add a new compatible device, add its OUI and name there.

## Acknowledgements

- [ear2ctl](https://gitlab.com/bharadwaj-raju/ear2ctl/) by Bharadwaj Raju — the base this is built on, and the [original reverse-engineering](https://bharadwaj-raju.github.io/posts/nothing-ear-2-on-linux/) of the Ear (2) protocol.
- [ear-web](https://github.com/radiance-project/ear-web) by the Radiance project — in particular [PR #122](https://github.com/radiance-project/ear-web/pull/122), which confirmed the Nothing Ear (3) is protocol-compatible with existing devices.
