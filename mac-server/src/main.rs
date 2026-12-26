//! LanScreen Mac Server
//!
//! Captures the virtual display, encodes H.264, and streams to the client.
//! For now: sends dummy frames to test the network pipeline.

use std::time::Duration;

use anyhow::Result;
use log::info;

mod capture;
mod encoder;
mod input;
mod network;

use network::FrameData;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    info!("LanScreen server starting...");

    // Start server and wait for a client to connect
    let conn = network::run_server(1920, 1080, 30).await?;
    info!("Client connected — starting stream");

    // --- Dummy frame loop (replace with real capture later) ---
    let frame_tx = conn.frame_tx;
    let mut connected = conn.connected;

    tokio::spawn(async move {
        let mut seq: u64 = 0;
        loop {
            // Generate a dummy "frame" — just some bytes with the seq number
            let dummy = format!("FRAME#{seq}").into_bytes();

            if frame_tx
                .send(FrameData {
                    data: dummy,
                    timestamp_us: seq * 33_333, // ~30fps
                })
                .await
                .is_err()
            {
                break;
            }

            if seq % 30 == 0 {
                info!("Sent frame #{seq}");
            }
            seq += 1;
            tokio::time::sleep(Duration::from_millis(33)).await;
        }
    });

    // Wait until client disconnects or Ctrl+C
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
