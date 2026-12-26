//! LanScreen Mac Server
//!
//! 1. Creates/identifies a virtual display for the extended screen.
//! 2. Captures frames from that display using ScreenCaptureKit.
//! 3. Encodes with VideoToolbox (H.264 hardware encoder).
//! 4. Streams encoded frames via UDP to the Windows client.
//! 5. Receives input events via TCP and injects them into macOS.

use anyhow::Result;
use log::info;

mod capture;
mod encoder;
mod input;
mod network;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    info!("LanScreen server starting...");
    info!("Control port: {}", lanscreen_common::CONTROL_PORT);
    info!("Video port:   {}", lanscreen_common::VIDEO_PORT);

    // TODO: Phase 1 — TCP listener for control channel
    // TODO: Phase 2 — Display capture
    // TODO: Phase 3 — H.264 encoding
    // TODO: Phase 4 — UDP streaming
    // TODO: Phase 5 — Input injection

    info!("Server ready. Waiting for client connection...");

    // Placeholder — keep the server alive
    tokio::signal::ctrl_c().await?;
    info!("Shutting down.");

    Ok(())
}
