//! LanScreen Windows Client
//!
//! Receives video stream and displays it. Sends input back to the Mac.
//! For now: connects, receives dummy frames, and logs them.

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
    let mut conn = network::connect_to_server(&server_ip).await?;
    info!(
        "Connected — display {}x{} @ {}Hz",
        conn.server_hello.display_width,
        conn.server_hello.display_height,
        conn.server_hello.refresh_rate,
    );

    // --- Dummy frame receiver (replace with decode+display later) ---
    let mut connected = conn.connected.clone();

    tokio::spawn(async move {
        let mut count: u64 = 0;
        while let Some(frame) = conn.frame_rx.recv().await {
            count += 1;
            if count % 30 == 0 {
                info!(
                    "Received frame #{} ({} bytes, ts={}µs)",
                    frame.seq,
                    frame.data.len(),
                    frame.timestamp_us,
                );
            }
        }
        info!("Frame receiver ended after {count} frames");
    });

    // Wait until disconnected or Ctrl+C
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
