//! LanScreen Windows Client
//!
//! 1. Discovers or connects to the Mac server on the LAN.
//! 2. Receives H.264 encoded frames via UDP.
//! 3. Decodes and displays them fullscreen.
//! 4. Captures local mouse/keyboard and sends them back via TCP.

use anyhow::Result;
use log::info;

mod decoder;
mod display;
mod input;
mod network;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    info!("LanScreen client starting...");

    // TODO: Phase 1 — Connect to server via TCP
    // TODO: Phase 2 — Receive UDP video stream
    // TODO: Phase 3 — Decode H.264 frames
    // TODO: Phase 4 — Display fullscreen
    // TODO: Phase 5 — Capture and send input

    info!("Client ready. Looking for server...");

    // Placeholder — keep the client alive
    tokio::signal::ctrl_c().await?;
    info!("Shutting down.");

    Ok(())
}
