//! LanScreen Windows Client
//!
//! Receives compressed video stream and displays it in a window.
//! Sends input back to the Mac server.

use std::env;

use anyhow::{Context, Result};
use log::info;

mod decoder;
mod display;
mod input;
mod network;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let server_ip = env::args()
        .nth(1)
        .context("Usage: lanscreen-client <server-ip>")?;

    info!("LanScreen client starting...");

    // Connect to server
    let conn = network::connect_to_server(&server_ip).await?;
    let width = conn.server_hello.display_width;
    let height = conn.server_hello.display_height;
    info!("Connected — display {width}x{height} @ {}Hz", conn.server_hello.refresh_rate);

    // Start the display window with input capture (runs in a background thread)
    display::start_display_loop(width, height, conn.frame_rx, conn.input_tx)?;
    info!("Display window opened — input forwarding active");

    // Wait until disconnected or Ctrl+C
    let mut connected = conn.connected;
    tokio::select! {
        _ = async {
            while *connected.borrow() {
                connected.changed().await.ok();
            }
        } => {
            info!("Server disconnected.");
        }
        _ = tokio::signal::ctrl_c() => {
            info!("Ctrl+C — shutting down.");
        }
    }

    Ok(())
}
