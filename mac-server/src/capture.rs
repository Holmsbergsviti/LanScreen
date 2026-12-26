//! Screen capture using the `scrap` crate.
//!
//! Captures the primary display at ~30fps. Each frame comes as BGRA pixels
//! which we convert to RGB, compress with LZ4, and hand to the network layer.

use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use log::{info, warn};
use scrap::{Capturer, Display};
use tokio::sync::mpsc;

use crate::network::FrameData;
use lanscreen_common::framing::compress_frame;

/// Info about the captured display.
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
}

/// Get the primary display dimensions.
pub fn get_display_info() -> Result<DisplayInfo> {
    let display = Display::primary().context("get primary display")?;
    Ok(DisplayInfo {
        width: display.width() as u32,
        height: display.height() as u32,
    })
}

/// Run the capture loop in a blocking thread (scrap is not async).
/// Creates the display and capturer inside the thread to avoid Send issues.
pub fn start_capture_loop(
    frame_tx: mpsc::Sender<FrameData>,
    target_fps: u32,
) -> Result<()> {
    let frame_duration = Duration::from_micros(1_000_000 / target_fps as u64);

    std::thread::spawn(move || {
        // Create Display and Capturer inside the thread (Display is !Send on X11)
        let display = match Display::primary() {
            Ok(d) => d,
            Err(e) => {
                warn!("Failed to get display: {e}");
                return;
            }
        };

        let width = display.width();
        let height = display.height();
        info!("Capture thread started: {width}x{height}");

        let mut capturer = match Capturer::new(display) {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to create capturer: {e}");
                return;
            }
        };

        let start = Instant::now();
        let mut seq: u64 = 0;

        loop {
            let frame_start = Instant::now();

            // Try to capture a frame
            match capturer.frame() {
                Ok(frame) => {
                    // Convert BGRA → RGB (3 bytes per pixel instead of 4)
                    let pixel_count = width * height;
                    let mut rgb = Vec::with_capacity(pixel_count * 3);

                    for pixel in frame.chunks_exact(4) {
                        // scrap gives BGRA on macOS
                        rgb.push(pixel[2]); // R
                        rgb.push(pixel[1]); // G
                        rgb.push(pixel[0]); // B
                    }

                    // Compress with LZ4
                    let compressed = compress_frame(&rgb);

                    let timestamp_us = start.elapsed().as_micros() as u64;

                    if seq % 30 == 0 {
                        let ratio = compressed.len() as f64 / rgb.len() as f64 * 100.0;
                        info!(
                            "Frame #{seq}: {width}x{height}, raw={}KB, compressed={}KB ({ratio:.0}%)",
                            rgb.len() / 1024,
                            compressed.len() / 1024,
                        );
                    }

                    // Send to network (non-blocking — drop frame if channel is full)
                    let _ = frame_tx.try_send(FrameData {
                        data: compressed,
                        timestamp_us,
                    });

                    seq += 1;
                }
                Err(e) => {
                    // WouldBlock means no new frame yet — just retry
                    if e.kind() != std::io::ErrorKind::WouldBlock {
                        warn!("Capture error: {e}");
                    }
                }
            }

            // Sleep to maintain target fps
            let elapsed = frame_start.elapsed();
            if elapsed < frame_duration {
                std::thread::sleep(frame_duration - elapsed);
            }
        }
    });

    Ok(())
}
