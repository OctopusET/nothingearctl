// nothingearctl — Linux controller for Nothing Ear earbuds
// Copyright (C) 2026 Sungjoon Moon
// Based on ear2ctl (C) 2024 Bharadwaj Raju
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version. This program is distributed WITHOUT ANY WARRANTY. See the GNU
// General Public License (the LICENSE file) for more details.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::fmt;
use std::process;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// Display an enum using the same kebab-case name clap parses it from,
/// so the two never drift apart.
macro_rules! display_via_value_enum {
    ($ty:ty) => {
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                self.to_possible_value()
                    .expect("no skipped variants")
                    .get_name()
                    .fmt(f)
            }
        }
    };
}

/// Every protocol frame begins with these three bytes.
const MAGIC: [u8; 3] = [0x55, 0x60, 0x01];

/// RFCOMM serial-port channel used by Nothing earbuds.
const DEFAULT_RFCOMM_CHANNEL: u8 = 15;

/// How long to wait for a single response frame before giving up.
const READ_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Parser)]
#[command(version, about = "Linux controller for Nothing earbuds")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
    /// RFCOMM channel to connect on (15 is correct for all known devices)
    #[arg(long, global = true, default_value_t = DEFAULT_RFCOMM_CHANNEL)]
    channel: u8,
}

/// A Nothing / CMF device recognised by its Bluetooth OUI (first three MAC bytes).
struct KnownDevice {
    oui: [u8; 3],
    name: &'static str,
}

/// Known Nothing earbuds. All share the same `0x55 0x60` RFCOMM protocol family;
/// add new entries here as more devices are confirmed compatible.
const KNOWN_DEVICES: &[KnownDevice] = &[
    KnownDevice { oui: [0x2C, 0xBE, 0xEB], name: "Ear (2)" },
    KnownDevice { oui: [0x2C, 0xBE, 0xEE], name: "Ear (3)" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Earbud {
    Left,
    Right,
}

#[derive(Args, Clone, Debug)]
#[group(requires_all = ["earbud", "shortcut", "action"])]
struct ShortcutsArgs {
    #[arg(required = false)]
    earbud: Earbud,
    #[arg(required = false)]
    shortcut: Shortcut,
    #[arg(required = false)]
    action: ShortcutAction,
}

#[derive(Subcommand)]
enum Commands {
    /// Device information
    Info,
    /// View and set pinch gestures
    Shortcuts {
        #[command(flatten)]
        set: Option<ShortcutsArgs>,
    },
    /// Control active noise cancellation
    Anc { mode: Option<AncMode> },
    /// Start or stop the ear tip fit test
    EarTipFitTest,
    /// Turn in-ear detection on or off
    InEarDetection { state: OnOff },
    /// Turn low latency mode on or off
    LowLatencyMode { state: OnOff },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OnOff {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum AncMode {
    High,
    Mid,
    Low,
    Adaptive,
    Transparency,
    Off,
}
display_via_value_enum!(AncMode);

impl From<AncMode> for u8 {
    fn from(val: AncMode) -> Self {
        match val {
            AncMode::Adaptive => 4,
            AncMode::High => 1,
            AncMode::Mid => 2,
            AncMode::Low => 3,
            AncMode::Transparency => 7,
            AncMode::Off => 5,
        }
    }
}

impl TryFrom<u8> for AncMode {
    type Error = bluer::Error;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            4 => Ok(AncMode::Adaptive),
            1 => Ok(AncMode::High),
            2 => Ok(AncMode::Mid),
            3 => Ok(AncMode::Low),
            7 => Ok(AncMode::Transparency),
            5 => Ok(AncMode::Off),
            _ => Err(err("could not decode response from device")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Shortcut {
    DoublePinch,
    TriplePinch,
    PinchHold,
    DoublePinchHold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ShortcutAction {
    SkipForward,
    SkipBack,
    VoiceAssistant,
    VolumeUp,
    VolumeDown,
    NoiseControlTransparencyOff,
    NoiseControlTransparencyActive,
    NoiseControlTransparencyActiveOff,
    NoiseControlActiveOff,
    NoAction,
}
display_via_value_enum!(ShortcutAction);

impl From<ShortcutAction> for u8 {
    fn from(val: ShortcutAction) -> Self {
        match val {
            ShortcutAction::SkipBack => 0x08,
            ShortcutAction::SkipForward => 0x09,
            ShortcutAction::VoiceAssistant => 0x0b,
            ShortcutAction::VolumeUp => 0x12,
            ShortcutAction::VolumeDown => 0x13,
            ShortcutAction::NoiseControlActiveOff => 0x14,
            ShortcutAction::NoiseControlTransparencyActive => 0x16,
            ShortcutAction::NoiseControlTransparencyActiveOff => 0xa,
            ShortcutAction::NoiseControlTransparencyOff => 0x15,
            ShortcutAction::NoAction => 0x01,
        }
    }
}

impl TryFrom<u8> for ShortcutAction {
    type Error = bluer::Error;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0x08 => Ok(ShortcutAction::SkipBack),
            0x09 => Ok(ShortcutAction::SkipForward),
            0x0b => Ok(ShortcutAction::VoiceAssistant),
            0x12 => Ok(ShortcutAction::VolumeUp),
            0x13 => Ok(ShortcutAction::VolumeDown),
            0x14 => Ok(ShortcutAction::NoiseControlActiveOff),
            0x16 => Ok(ShortcutAction::NoiseControlTransparencyActive),
            0xa => Ok(ShortcutAction::NoiseControlTransparencyActiveOff),
            0x15 => Ok(ShortcutAction::NoiseControlTransparencyOff),
            0x01 => Ok(ShortcutAction::NoAction),
            _ => Err(err("could not decode response from device")),
        }
    }
}

/// Build a `bluer::Error` carrying a human-readable message.
fn err(message: impl Into<String>) -> bluer::Error {
    bluer::Error { kind: bluer::ErrorKind::Failed, message: message.into() }
}

/// CRC-16/MODBUS (poly 0x8005, init 0xFFFF, reflected in/out), appended
/// little-endian. Checksums every frame in both directions.
fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= byte as u16;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001; // 0x8005 reflected
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Assemble a command frame: MAGIC, command, flags, little-endian payload
/// length, sequence byte, payload, then the CRC.
fn frame(cmd: u8, flags: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(MAGIC.len() + 5 + payload.len() + 2);
    f.extend_from_slice(&MAGIC);
    f.push(cmd);
    f.push(flags);
    f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    f.push(seq);
    f.extend_from_slice(payload);
    f.extend_from_slice(&crc16(&f).to_le_bytes());
    f
}

/// A decoded response frame. We only care about the command byte and payload.
struct Frame {
    cmd: u8,
    payload: Vec<u8>,
}

/// Read exactly one frame from the stream, using its length field rather than a
/// fixed size, and verify its checksum. Bounded by `READ_TIMEOUT` so a device
/// that never answers can't hang us.
async fn read_frame(stream: &mut bluer::rfcomm::Stream) -> bluer::Result<Frame> {
    let mut header = [0_u8; 8];
    timeout(READ_TIMEOUT, stream.read_exact(&mut header))
        .await
        .map_err(|_| err("timed out waiting for a response from the device"))??;
    if header[..3] != MAGIC {
        return Err(err("received a malformed frame from the device"));
    }
    let payload_len = u16::from_le_bytes([header[5], header[6]]) as usize;
    let mut rest = vec![0_u8; payload_len + 2];
    timeout(READ_TIMEOUT, stream.read_exact(&mut rest))
        .await
        .map_err(|_| err("timed out waiting for a response from the device"))??;
    let (payload, crc) = rest.split_at(payload_len);
    let mut framed = header.to_vec();
    framed.extend_from_slice(payload);
    if crc16(&framed) != u16::from_le_bytes([crc[0], crc[1]]) {
        return Err(err("response failed checksum verification"));
    }
    Ok(Frame { cmd: header[3], payload: payload.to_vec() })
}

/// The device reports info as newline-separated `section,key,value` records
/// (e.g. `2,4,SH10252542004620`). Return the first value for the given key.
fn info_field(payload: &[u8], key: &str) -> Option<String> {
    String::from_utf8_lossy(payload).lines().find_map(|line| {
        let mut parts = line.trim().split(',');
        let _section = parts.next()?;
        let k = parts.next()?;
        let value = parts.next()?.trim();
        (k == key && !value.is_empty()).then(|| value.to_string())
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("error: {}", e.message);
        process::exit(1);
    }
}

async fn run() -> bluer::Result<()> {
    let args = Cli::parse();
    let session = bluer::Session::new()
        .await
        .map_err(|_| err("Could not connect to the Bluetooth daemon over D-Bus."))?;
    let adapter = session
        .default_adapter()
        .await
        .map_err(|_| err("No Bluetooth adapter found."))?;
    adapter
        .set_powered(true)
        .await
        .map_err(|_| err("Bluetooth seems to be disabled. Please enable Bluetooth."))?;

    // Find a paired, connected device with a known Nothing OUI.
    let mut paired_model = None;
    let mut connected = None;
    for addr in adapter.device_addresses().await? {
        let bluer::Address(bytes) = addr;
        let Some(dev) = KNOWN_DEVICES.iter().find(|d| d.oui == bytes[..3]) else {
            continue;
        };
        paired_model = Some(dev.name);
        if adapter.device(addr)?.is_connected().await.unwrap_or(false) {
            connected = Some((addr, dev.name));
            break;
        }
    }
    let (device_address, model) = match connected {
        Some(found) => found,
        None => {
            return Err(err(match paired_model {
                Some(m) => format!(
                    "Found Nothing {m} paired but not connected. Connect your earbuds and try again."
                ),
                None => "Couldn't find any known Nothing earbuds paired. Make sure they're paired."
                    .to_string(),
            }))
        }
    };

    let mut stream = bluer::rfcomm::Stream::connect(bluer::rfcomm::SocketAddr {
        addr: device_address,
        channel: args.channel,
    })
    .await
    .map_err(|_| err(format!("Couldn't connect to Nothing {model}.")))?;

    match args.command {
        Commands::Anc { mode: None } => {
            stream.write_all(&frame(0x1e, 0xc0, 0x0c, &[0x03])).await?;
            let resp = read_frame(&mut stream).await?;
            let mode = resp
                .payload
                .get(1)
                .ok_or_else(|| err("could not decode response from device"))?;
            println!("ANC: {}", AncMode::try_from(*mode)?);
        }
        Commands::Anc { mode: Some(mode) } => {
            stream
                .write_all(&frame(0x0f, 0xf0, 0xcd, &[0x01, mode.into(), 0x00]))
                .await?;
        }
        Commands::InEarDetection { state } => {
            let (seq, value) = match state {
                OnOff::On => (0x26, 0x01),
                OnOff::Off => (0x25, 0x00),
            };
            stream
                .write_all(&frame(0x04, 0xf0, seq, &[0x01, 0x01, value]))
                .await?;
        }
        Commands::LowLatencyMode { state } => {
            let (seq, payload) = match state {
                OnOff::On => (0x27, [0x01, 0x00]),
                OnOff::Off => (0x28, [0x02, 0x00]),
            };
            stream.write_all(&frame(0x40, 0xf0, seq, &payload)).await?;
        }
        Commands::EarTipFitTest => {
            stream.write_all(&frame(0x0a, 0xc0, 0x29, &[])).await?;
            stream.write_all(&frame(0x14, 0xf0, 0x2a, &[0x01])).await?;
            // The result arrives asynchronously in a frame with command byte
            // 0x0d once the test tones finish; earlier frames just acknowledge
            // the start. Its payload holds the left and right seal results.
            let result = loop {
                let f = read_frame(&mut stream).await?;
                if f.cmd == 0x0d && f.payload.len() >= 2 {
                    break f.payload;
                }
            };
            let text = |r: u8| match r {
                0 => "OK",
                _ => "adjust fit, or try a different tip size",
            };
            println!("left ear:  {}", text(result[0]));
            println!("right ear: {}", text(result[1]));
        }
        Commands::Info => {
            println!("Model: Nothing {}", model);
            println!("Address: {}", device_address);
            stream.write_all(&frame(0x42, 0xc0, 0x03, &[])).await?;
            let fw = read_frame(&mut stream).await?;
            println!("Firmware version: {}", String::from_utf8_lossy(&fw.payload));
            stream.write_all(&frame(0x06, 0xc0, 0x05, &[])).await?;
            let info = read_frame(&mut stream).await?;
            match info_field(&info.payload, "4") {
                Some(serial) => println!("Serial number: {}", serial),
                None => println!("Serial number: unknown"),
            }
        }
        Commands::Shortcuts { set: None } => {
            stream.write_all(&frame(0x18, 0xc0, 0x51, &[])).await?;
            let resp = read_frame(&mut stream).await?;
            // Each gesture's action byte sits at a fixed offset in the payload.
            let action = |offset: usize| -> bluer::Result<ShortcutAction> {
                let byte = resp
                    .payload
                    .get(offset)
                    .ok_or_else(|| err("could not decode response from device"))?;
                ShortcutAction::try_from(*byte)
            };
            println!("left:");
            println!("\tdouble-pinch: {}", action(4)?);
            println!("\ttriple-pinch: {}", action(12)?);
            println!("\tpinch-hold: {}", action(20)?);
            println!("\tdouble-pinch-hold: {}", action(28)?);
            println!("right:");
            println!("\tdouble-pinch: {}", action(8)?);
            println!("\ttriple-pinch: {}", action(16)?);
            println!("\tpinch-hold: {}", action(24)?);
            println!("\tdouble-pinch-hold: {}", action(32)?);
        }
        Commands::Shortcuts { set: Some(set) } => {
            let earbud = match set.earbud {
                Earbud::Left => 0x01,
                Earbud::Right => 0x02,
            };
            let shortcut = match set.shortcut {
                Shortcut::DoublePinch => 0x02,
                Shortcut::TriplePinch => 0x03,
                Shortcut::PinchHold => 0x07,
                Shortcut::DoublePinchHold => 0x09,
            };
            stream
                .write_all(&frame(0x03, 0xf0, 0x55, &[0x01, 0x02, earbud, shortcut, set.action.into()]))
                .await?;
        }
    }

    Ok(())
}
