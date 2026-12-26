//! Screen capture using the `scrap` crate.
//!
//! Captures the primary display at ~30fps. Each frame comes as BGRA pixels
//! which we convert to RGB, compress with LZ4, and hand to the network layer.
//!
//! On macOS Retina displays, the capture resolution is higher than the logical
//! display size. We detect the actual pixel dimensions from the first captured
//! frame and handle stride (row padding) correctly.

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

/// Get the actual capture dimensions of the primary display.
///
/// On macOS Retina, `Display::width()/height()` returns logical points (e.g. 1440×900)
/// but `Capturer::frame()` returns native pixels (e.g. 2880×1800). We capture one
/// test frame to detect the real pixel dimensions.
pub fn get_display_info() -> Result<DisplayInfo> {
    let display = Display::primary().context("get primary display")?;
    let logical_w = display.width();
    let logical_h = display.height();

    let mut capturer = Capturer::new(display).context("create capturer for display info")?;

    let mut actual_w = logical_w;
    let mut actual_h = logical_h;

    // Try to capture one frame to detect actual pixel dimensions
    for _ in 0..60 {
        match capturer.frame() {
            Ok(frame) => {
                let frame_bytes = frame.len();

                // Try common Retina scale factors (1×, 2×, 3×)
                for scale in 1u32..=3 {
                    let test_h = logical_h * scale as usize;
                    if frame_bytes % test_h == 0 {
                        let stride = frame_bytes / test_h;
                        let test_w = logical_w * scale as usize;
                        // Stride must be >= width*4 and within a reasonable alignment pad
                        if stride >= test_w * 4 && stride <= (test_w + 64) * 4 {
                            actual_w = test_w;
                            actual_h = test_h;
                            info!(
                                "Detected capture resolution: {actual_w}x{actual_h} \
                                 (logical {logical_w}x{logical_h}, scale {scale}x, stride {stride})"
                            );
                            break;
                        }
                    }
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(e) => {
                warn!("Test capture failed: {e}, using logical dimensions {logical_w}x{logical_h}");
                break;
            }
        }
    }

    drop(capturer);

    Ok(DisplayInfo {
        width: actual_w as u32,
        height: actual_h as u32,
    })
}

/// Run the capture loop in a blocking thread (scrap is not async).
/// Creates the display and capturer inside the thread to avoid Send issues.
pub fn start_capture_loop(
    frame_tx: mpsc::Sender<FrameData>,
    target_fps: u32,
    capture_width: u32,
    capture_height: u32,
) -> Result<()> {
    let frame_duration = Duration::from_micros(1_000_000 / target_fps as u64);
    let width = capture_width as usize;
    let height = capture_height as usize;

    std::thread::spawn(move || {
        // Create Display and Capturer inside the thread (Display is !Send on X11)
        let display = match Display::primary() {
            Ok(d) => d,
            Err(e) => {
                warn!("Failed to get display: {e}");
                return;
            }
        };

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
                    // Compute stride (bytes per row) from actual buffer size
                    let stride = frame.len() / height;

                    // Convert BGRA → RGB, handling stride correctly
                    let mut rgb = Vec::with_capacity(width * height * 3);
                    for y in 0..height {
                        let row_start = y * stride;
                        for x in 0..width {
                            let offset = row_start + x * 4;
                            // scrap gives BGRA on macOS
                            rgb.push(frame[offset + 2]); // R
                            rgb.push(frame[offset + 1]); // G
                            rgb.push(frame[offset]);     // B
                        }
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
