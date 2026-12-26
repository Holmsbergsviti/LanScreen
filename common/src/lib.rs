//! Shared protocol definitions for LanScreen.
//!
//! All messages between the Mac server and Windows client use these types,
//! serialized with bincode over TCP (control) or UDP (video frames).

pub mod framing;

use serde::{Deserialize, Serialize};

// ── Network defaults ──────────────────────────────────────────────────

/// Default TCP port for the control channel (input events, handshake).
pub const CONTROL_PORT: u16 = 29170;

/// Default UDP port for the video stream.
pub const VIDEO_PORT: u16 = 29171;

/// Magic bytes for discovery broadcast.
pub const DISCOVERY_MAGIC: &[u8; 8] = b"LANSCR\x01\x00";

// ── Handshake ─────────────────────────────────────────────────────────

/// Sent by the server on TCP connect to tell the client about the stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerHello {
    pub version: u8,
    pub display_width: u32,
    pub display_height: u32,
    pub refresh_rate: u8,
}

/// Sent by the client to acknowledge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientHello {
    pub version: u8,
    pub client_name: String,
}

// ── Input events (client → server over TCP) ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputEvent {
    MouseMove { x: f64, y: f64 },
    MouseButton { button: MouseButton, pressed: bool },
    MouseScroll { dx: f64, dy: f64 },
    Key { code: u32, pressed: bool, modifiers: u8 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

// ── Video frame header (prepended to each UDP packet group) ───────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameHeader {
    /// Monotonic frame number.
    pub seq: u64,
    /// Timestamp in microseconds since stream start.
    pub timestamp_us: u64,
    /// Total byte length of the encoded frame.
    pub data_len: u32,
    /// How many UDP packets this frame is split into.
    pub chunk_count: u16,
    /// Index of this chunk (0-based).
    pub chunk_index: u16,
}

// ── Control messages (bidirectional over TCP) ─────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ControlMessage {
    /// Client is sending an input event.
    Input(InputEvent),
    /// Server is updating display parameters (e.g. resolution change).
    DisplayChanged {
        width: u32,
        height: u32,
    },
    /// Either side requesting a clean disconnect.
    Disconnect,
    /// Ping/pong for latency measurement.
    Ping(u64),
    Pong(u64),
}
