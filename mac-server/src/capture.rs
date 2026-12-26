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
/// Uses Core Graphics to get the real native pixel dimensions, since
/// `Display::width()/height()` returns scaled logical points on Retina displays
/// and the native resolution may not be an integer multiple of the logical one.
pub fn get_display_info() -> Result<DisplayInfo> {
    let display = Display::primary().context("get primary display")?;
    let logical_w = display.width();
    let logical_h = display.height();

    // Use CG to get native pixel dimensions
    #[cfg(target_os = "macos")]
    let (pixel_w, pixel_h) = {
        extern "C" {
            fn CGMainDisplayID() -> u32;
            fn CGDisplayPixelsWide(display: u32) -> usize;
            fn CGDisplayPixelsHigh(display: u32) -> usize;
        }
        let did = unsafe { CGMainDisplayID() };
        let pw = unsafe { CGDisplayPixelsWide(did) };
        let ph = unsafe { CGDisplayPixelsHigh(did) };
        info!(
            "Display: logical {logical_w}x{logical_h}, native pixels {pw}x{ph}"
        );
        (pw, ph)
    };

    #[cfg(not(target_os = "macos"))]
    let (pixel_w, pixel_h) = (logical_w, logical_h);

    Ok(DisplayInfo {
        width: pixel_w as u32,
        height: pixel_h as u32,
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

                    // Log first pixel bytes once to identify the format
                    if seq == 0 && frame.len() >= 4 {
                        info!(
                            "First pixel bytes: [{:#04x}, {:#04x}, {:#04x}, {:#04x}] — \
                             if alpha=0xff that byte is the alpha channel",
                            frame[0], frame[1], frame[2], frame[3]
                        );
                    }

                    // Detect byte order: if byte 0 is 0xFF, format is ARGB;
                    // if byte 3 is 0xFF, format is BGRA
                    let alpha_first = frame.len() >= 4 && frame[0] == 0xFF && frame[3] != 0xFF;

                    // Convert pixel data → RGB, handling stride correctly
                    let mut rgb = Vec::with_capacity(width * height * 3);
                    for y in 0..height {
                        let row_start = y * stride;
                        for x in 0..width {
                            let offset = row_start + x * 4;
                            if alpha_first {
                                // ARGB: [A, R, G, B]
                                rgb.push(frame[offset + 1]); // R
                                rgb.push(frame[offset + 2]); // G
                                rgb.push(frame[offset + 3]); // B
                            } else {
                                // BGRA: [B, G, R, A]
                                rgb.push(frame[offset + 2]); // R
                                rgb.push(frame[offset + 1]); // G
                                rgb.push(frame[offset]);     // B
                            }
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
