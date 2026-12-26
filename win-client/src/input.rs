//! Input capture — reads mouse and keyboard from the minifb window
//! and sends them as InputEvents to the server over TCP.

use log::info;
use minifb::{Key, MouseButton as MfbButton, MouseMode, Window};
use tokio::sync::mpsc;

use lanscreen_common::{InputEvent, MouseButton};

/// Key mapping from minifb Key to a virtual key code.
/// We use a simplified code space: ASCII for printable keys,
/// 0xF0+ range for special keys.
fn key_to_code(key: Key) -> u32 {
    match key {
        // Letters
        Key::A => b'A' as u32,
        Key::B => b'B' as u32,
        Key::C => b'C' as u32,
        Key::D => b'D' as u32,
        Key::E => b'E' as u32,
        Key::F => b'F' as u32,
        Key::G => b'G' as u32,
        Key::H => b'H' as u32,
        Key::I => b'I' as u32,
        Key::J => b'J' as u32,
        Key::K => b'K' as u32,
        Key::L => b'L' as u32,
        Key::M => b'M' as u32,
        Key::N => b'N' as u32,
        Key::O => b'O' as u32,
        Key::P => b'P' as u32,
        Key::Q => b'Q' as u32,
        Key::R => b'R' as u32,
        Key::S => b'S' as u32,
        Key::T => b'T' as u32,
        Key::U => b'U' as u32,
        Key::V => b'V' as u32,
        Key::W => b'W' as u32,
        Key::X => b'X' as u32,
        Key::Y => b'Y' as u32,
        Key::Z => b'Z' as u32,
        // Numbers
        Key::Key0 => b'0' as u32,
        Key::Key1 => b'1' as u32,
        Key::Key2 => b'2' as u32,
        Key::Key3 => b'3' as u32,
        Key::Key4 => b'4' as u32,
        Key::Key5 => b'5' as u32,
        Key::Key6 => b'6' as u32,
        Key::Key7 => b'7' as u32,
        Key::Key8 => b'8' as u32,
        Key::Key9 => b'9' as u32,
        // Special keys
        Key::Space => b' ' as u32,
        Key::Enter => 0xF001,
        Key::Escape => 0xF002,
        Key::Backspace => 0xF003,
        Key::Tab => 0xF004,
        Key::Delete => 0xF005,
        Key::Up => 0xF010,
        Key::Down => 0xF011,
        Key::Left => 0xF012,
        Key::Right => 0xF013,
        Key::LeftShift | Key::RightShift => 0xF020,
        Key::LeftCtrl | Key::RightCtrl => 0xF021,
        Key::LeftAlt | Key::RightAlt => 0xF022,
        Key::LeftSuper | Key::RightSuper => 0xF023,
        Key::Home => 0xF030,
        Key::End => 0xF031,
        Key::PageUp => 0xF032,
        Key::PageDown => 0xF033,
        // Punctuation
        Key::Comma => b',' as u32,
        Key::Period => b'.' as u32,
        Key::Slash => b'/' as u32,
        Key::Semicolon => b';' as u32,
        Key::Apostrophe => b'\'' as u32,
        Key::LeftBracket => b'[' as u32,
        Key::RightBracket => b']' as u32,
        Key::Backslash => b'\\' as u32,
        Key::Minus => b'-' as u32,
        Key::Equal => b'=' as u32,
        Key::Backquote => b'`' as u32,
        // F-keys
        Key::F1 => 0xF101,
        Key::F2 => 0xF102,
        Key::F3 => 0xF103,
        Key::F4 => 0xF104,
        Key::F5 => 0xF105,
        Key::F6 => 0xF106,
        Key::F7 => 0xF107,
        Key::F8 => 0xF108,
        Key::F9 => 0xF109,
        Key::F10 => 0xF10A,
        Key::F11 => 0xF10B,
        Key::F12 => 0xF10C,
        _ => 0xFFFF, // unknown
    }
}

/// All tracked keys for press/release detection.
const TRACKED_KEYS: &[Key] = &[
    Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H,
    Key::I, Key::J, Key::K, Key::L, Key::M, Key::N, Key::O, Key::P,
    Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X,
    Key::Y, Key::Z,
    Key::Key0, Key::Key1, Key::Key2, Key::Key3, Key::Key4,
    Key::Key5, Key::Key6, Key::Key7, Key::Key8, Key::Key9,
    Key::Space, Key::Enter, Key::Backspace, Key::Tab, Key::Delete,
    Key::Up, Key::Down, Key::Left, Key::Right,
    Key::LeftShift, Key::RightShift, Key::LeftCtrl, Key::RightCtrl,
    Key::LeftAlt, Key::RightAlt, Key::LeftSuper, Key::RightSuper,
    Key::Home, Key::End, Key::PageUp, Key::PageDown,
    Key::Comma, Key::Period, Key::Slash, Key::Semicolon, Key::Apostrophe,
    Key::LeftBracket, Key::RightBracket, Key::Backslash, Key::Minus,
    Key::Equal, Key::Backquote,
    Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6,
    Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
];

/// Poll the window for mouse and keyboard state and send InputEvents.
/// Call this every frame from the display loop.
pub fn poll_input(
    window: &Window,
    input_tx: &mpsc::Sender<InputEvent>,
    prev_keys: &mut Vec<bool>,
    prev_mouse: &mut [bool; 3],
    prev_mouse_pos: &mut (f32, f32),
    display_width: u32,
    display_height: u32,
) {
    // --- Mouse position ---
    if let Some((mx, my)) = window.get_mouse_pos(MouseMode::Clamp) {
        if (mx - prev_mouse_pos.0).abs() > 0.5 || (my - prev_mouse_pos.1).abs() > 0.5 {
            // Normalize to display coordinates
            let (win_w, win_h) = window.get_size();
            let x = mx as f64 / win_w as f64 * display_width as f64;
            let y = my as f64 / win_h as f64 * display_height as f64;

            let _ = input_tx.try_send(InputEvent::MouseMove { x, y });
            *prev_mouse_pos = (mx, my);
        }
    }

    // --- Mouse buttons ---
    let buttons = [
        (MfbButton::Left, MouseButton::Left, 0),
        (MfbButton::Right, MouseButton::Right, 1),
        (MfbButton::Middle, MouseButton::Middle, 2),
    ];
    for (mfb_btn, ls_btn, idx) in buttons {
        let pressed = window.get_mouse_down(mfb_btn);
        if pressed != prev_mouse[idx] {
            let _ = input_tx.try_send(InputEvent::MouseButton {
                button: ls_btn,
                pressed,
            });
            prev_mouse[idx] = pressed;
        }
    }

    // --- Mouse scroll ---
    if let Some((sx, sy)) = window.get_scroll_wheel() {
        if sx.abs() > 0.01 || sy.abs() > 0.01 {
            let _ = input_tx.try_send(InputEvent::MouseScroll {
                dx: sx as f64,
                dy: sy as f64,
            });
        }
    }

    // --- Keyboard ---
    for (i, &key) in TRACKED_KEYS.iter().enumerate() {
        let pressed = window.is_key_down(key);
        if pressed != prev_keys[i] {
            let code = key_to_code(key);
            if code != 0xFFFF {
                let _ = input_tx.try_send(InputEvent::Key {
                    code,
                    pressed,
                    modifiers: 0, // TODO: build modifier bitmask
                });
            }
            prev_keys[i] = pressed;
        }
    }
}

/// Number of tracked keys — use this to initialize the prev_keys vec.
pub fn tracked_key_count() -> usize {
    TRACKED_KEYS.len()
}

/// Log a summary of input state.
pub fn log_input_stats(event_count: u64) {
    if event_count > 0 && event_count % 1000 == 0 {
        info!("Sent {event_count} input events");
    }
}
