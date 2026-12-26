//! LanScreen Mac Server
//!
//! Captures the primary display, compresses with LZ4, and streams to the client.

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

    // Get display info first
    let display_info = capture::get_display_info()?;
    info!(
        "Primary display: {}x{}",
        display_info.width, display_info.height
    );

    // Start server and wait for a client to connect
    let conn =
        network::run_server(display_info.width, display_info.height, 30).await?;
    info!("Client connected — starting capture");

    // Start the real screen capture loop (runs in a background thread)
    capture::start_capture_loop(conn.frame_tx, 30)?;

    // Wait until client disconnects or Ctrl+C
    let mut connected = conn.connected;
    tokio::select! {
        _ = async {
            while *connected.borrow() {
                connected.changed().await.ok();
            }
        } => {
            info!("Client disconnected.");
        }
        _ = tokio::signal::ctrl_c() => {
            info!("Ctrl+C — shutting down.");
        }
    }

    Ok(())
}
