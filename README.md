# LanScreen

Use your Windows laptop as a second monitor for your Mac — over your local network.

Drag windows to your extended display on the Mac, and they appear on the Windows laptop's screen. Mouse and keyboard on the Mac control both.

## How it works

```
┌──────────────┐         LAN (Wi-Fi)        ┌──────────────┐
│   Mac         │  ───── H.264/UDP ──────▶  │   Windows     │
│   (server)    │  ◀──── Input/TCP ───────  │   (client)    │
│               │                            │               │
│  Virtual      │                            │  Fullscreen   │
│  Display ─────┤                            │  Decoder +    │
│  + Capture    │                            │  Renderer     │
└──────────────┘                            └──────────────┘
```

**Mac server:**
- Creates a virtual display (extended monitor)
- Captures frames with ScreenCaptureKit
- Encodes H.264 via VideoToolbox (hardware)
- Streams over UDP

**Windows client:**
- Receives and decodes the H.264 stream
- Renders fullscreen on the laptop display
- Forwards mouse/keyboard input back to the Mac

## Requirements

- Both machines on the same Wi-Fi / LAN
- macOS 12.3+ (ScreenCaptureKit)
- Windows 10+ (Media Foundation)
- Rust 1.75+

## Building

```bash
# Mac server (run on Mac)
cargo build --release -p lanscreen-server

# Windows client (run on Windows)
cargo build --release -p lanscreen-client
```

## Usage

```bash
# On your Mac
lanscreen-server

# On your Windows laptop
lanscreen-client <mac-ip-address>
```

## Project Structure

```
LanScreen/
├── common/          # Shared protocol, types, constants
├── mac-server/      # macOS display capture + streaming
│   └── src/
│       ├── main.rs
│       ├── capture.rs    # ScreenCaptureKit display capture
│       ├── encoder.rs    # VideoToolbox H.264 encoding
│       ├── input.rs      # CGEvent input injection
│       └── network.rs    # TCP/UDP server
└── win-client/      # Windows display + input forwarding
    └── src/
        ├── main.rs
        ├── decoder.rs    # Media Foundation H.264 decoding
        ├── display.rs    # Fullscreen rendering
        ├── input.rs      # Raw input capture
        └── network.rs    # TCP/UDP client
```

## License

MIT
