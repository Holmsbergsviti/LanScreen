//! Display module — renders received frames in a fullscreen window using `minifb`.
//!
//! Receives LZ4-compressed RGB data, decompresses it, converts to u32 ARGB
//! (which minifb expects), and blits to the window. Also polls mouse/keyboard
//! input and sends events to the server.

use anyhow::Result;
use log::{info, warn};
use minifb::{Key, Window, WindowOptions};
use tokio::sync::mpsc;

use crate::input;
use crate::network::ReceivedFrame;
use lanscreen_common::framing::decompress_frame;
use lanscreen_common::InputEvent;

/// Run the display window in a blocking thread.
/// Returns when the window is closed or the frame channel drops.
pub fn start_display_loop(
    width: u32,
    height: u32,
    mut frame_rx: mpsc::Receiver<ReceivedFrame>,
    input_tx: mpsc::Sender<InputEvent>,
) -> Result<()> {
    let w = width as usize;
    let h = height as usize;

    std::thread::spawn(move || {
        let mut window = match Window::new(
            "LanScreen",
            w,
            h,
            WindowOptions {
                borderless: false,
                resize: true,
                scale: minifb::Scale::FitScreen,
                ..WindowOptions::default()
            },
        ) {
            Ok(win) => win,
            Err(e) => {
                warn!("Failed to create window: {e}");
                return;
            }
        };

        // Limit update rate to avoid busy-looping
        window.set_target_fps(60);

        let mut buffer = vec![0u32; w * h];
        let mut frame_count: u64 = 0;

        // Input tracking state
        let mut prev_keys = vec![false; input::tracked_key_count()];
        let mut prev_mouse = [false; 3];
        let mut prev_mouse_pos = (0.0f32, 0.0f32);

        while window.is_open() && !window.is_key_down(Key::Escape) {
            // Poll input from window and send events
            input::poll_input(
                &window,
                &input_tx,
                &mut prev_keys,
                &mut prev_mouse,
                &mut prev_mouse_pos,
                width,
                height,
            );

            // Drain to latest frame (skip old ones)
            let mut latest: Option<ReceivedFrame> = None;
            while let Ok(frame) = frame_rx.try_recv() {
                latest = Some(frame);
            }

            if let Some(frame) = latest {
                // Decompress LZ4
                match decompress_frame(&frame.data) {
                    Ok(rgb) => {
                        let expected = w * h * 3;
                        if rgb.len() == expected {
                            // Convert RGB → u32 ARGB for minifb
                            rgb_to_argb(&rgb, &mut buffer, w, h);
                            frame_count += 1;

                            if frame_count % 60 == 0 {
                                info!("Displayed {frame_count} frames (seq={})", frame.seq);
                            }
                        } else {
                            warn!(
                                "Frame size mismatch: got {} bytes, expected {} ({w}x{h}x3)",
                                rgb.len(),
                                expected,
                            );
                        }
                    }
                    Err(e) => {
                        warn!("Decompress error: {e}");
                    }
                }
            }

            // Blit buffer to window
            if let Err(e) = window.update_with_buffer(&buffer, w, h) {
                warn!("Window update error: {e}");
                break;
            }
        }

        info!("Display window closed after {frame_count} frames");
    });

    Ok(())
}

/// Convert packed RGB bytes to u32 ARGB (0x00RRGGBB) for minifb.
fn rgb_to_argb(rgb: &[u8], buffer: &mut [u32], width: usize, height: usize) {
    let pixels = width * height;
    for i in 0..pixels {
        let r = rgb[i * 3] as u32;
        let g = rgb[i * 3 + 1] as u32;
        let b = rgb[i * 3 + 2] as u32;
        buffer[i] = (r << 16) | (g << 8) | b;
    }
}
