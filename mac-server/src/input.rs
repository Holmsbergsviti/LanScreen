//! Input replay — receives InputEvents and injects them into macOS via Core Graphics.
//!
//! On non-macOS platforms, this module logs events but does nothing.

use log::info;
use tokio::sync::mpsc;

use lanscreen_common::InputEvent;

/// Start the input replay loop. Receives InputEvents and injects them.
pub fn start_input_loop(mut input_rx: mpsc::Receiver<InputEvent>) {
    std::thread::spawn(move || {
        let mut event_count: u64 = 0;

        while let Some(event) = input_rx.blocking_recv() {
            replay_event(&event);
            event_count += 1;
            if event_count % 1000 == 0 {
                info!("Replayed {event_count} input events");
            }
        }

        info!("Input replay loop ended after {event_count} events");
    });
}

#[cfg(target_os = "macos")]
fn replay_event(event: &InputEvent) {
    use lanscreen_common::MouseButton;
    use log::warn;
    use core_graphics::event::{
        CGEvent, CGEventTapLocation, CGEventType, CGMouseButton, ScrollEventUnit,
    };
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use core_graphics::geometry::CGPoint;

    let source = match CGEventSource::new(CGEventSourceStateID::HIDSystemState) {
        Ok(s) => s,
        Err(_) => {
            warn!("Failed to create CGEventSource");
            return;
        }
    };

    match event {
        InputEvent::MouseMove { x, y } => {
            let point = CGPoint::new(*x, *y);
            if let Ok(ev) = CGEvent::new_mouse_event(
                source,
                CGEventType::MouseMoved,
                point,
                CGMouseButton::Left,
            ) {
                ev.post(CGEventTapLocation::HID);
            }
        }
        InputEvent::MouseButton { button, pressed } => {
            let point = get_cursor_position();
            let (event_type, cg_button) = match (button, pressed) {
                (MouseButton::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
                (MouseButton::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
                (MouseButton::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
                (MouseButton::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
                (MouseButton::Middle, true) => {
                    (CGEventType::OtherMouseDown, CGMouseButton::Center)
                }
                (MouseButton::Middle, false) => {
                    (CGEventType::OtherMouseUp, CGMouseButton::Center)
                }
            };

            if let Ok(ev) = CGEvent::new_mouse_event(source, event_type, point, cg_button) {
                ev.post(CGEventTapLocation::HID);
            }
        }
        InputEvent::MouseScroll { dx, dy } => {
            if let Ok(ev) =
                CGEvent::new_scroll_event(source, ScrollEventUnit::PIXEL, 2, *dy as i32, *dx as i32, 0)
            {
                ev.post(CGEventTapLocation::HID);
            }
        }
        InputEvent::Key { code, pressed, .. } => {
            if let Some(keycode) = code_to_macos_keycode(*code) {
                if let Ok(ev) = CGEvent::new_keyboard_event(source, keycode, *pressed) {
                    ev.post(CGEventTapLocation::HID);
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn get_cursor_position() -> core_graphics::geometry::CGPoint {
    // Get current cursor position from Core Graphics
    let event = core_graphics::event::CGEvent::new(
        core_graphics::event_source::CGEventSource::new(
            core_graphics::event_source::CGEventSourceStateID::HIDSystemState,
        )
        .unwrap(),
    )
    .unwrap();
    event.location()
}

/// Map our virtual key codes back to macOS keycodes (CGKeyCode = u16).
#[cfg(target_os = "macos")]
fn code_to_macos_keycode(code: u32) -> Option<u16> {
    // macOS virtual keycodes
    Some(match code {
        // Letters (macOS keycodes)
        b'A' => 0x00,
        b'S' => 0x01,
        b'D' => 0x02,
        b'F' => 0x03,
        b'H' => 0x04,
        b'G' => 0x05,
        b'Z' => 0x06,
        b'X' => 0x07,
        b'C' => 0x08,
        b'V' => 0x09,
        b'B' => 0x0B,
        b'Q' => 0x0C,
        b'W' => 0x0D,
        b'E' => 0x0E,
        b'R' => 0x0F,
        b'Y' => 0x10,
        b'T' => 0x11,
        b'O' => 0x1F,
        b'U' => 0x20,
        b'I' => 0x22,
        b'P' => 0x23,
        b'L' => 0x25,
        b'J' => 0x26,
        b'K' => 0x28,
        b'N' => 0x2D,
        b'M' => 0x2E,
        // Numbers
        b'1' => 0x12,
        b'2' => 0x13,
        b'3' => 0x14,
        b'4' => 0x15,
        b'5' => 0x17,
        b'6' => 0x16,
        b'7' => 0x1A,
        b'8' => 0x1C,
        b'9' => 0x19,
        b'0' => 0x1D,
        // Special
        b' ' => 0x31,     // Space
        0xF001 => 0x24,    // Enter/Return
        0xF002 => 0x35,    // Escape
        0xF003 => 0x33,    // Backspace/Delete
        0xF004 => 0x30,    // Tab
        0xF005 => 0x75,    // Forward Delete
        // Arrow keys
        0xF010 => 0x7E,    // Up
        0xF011 => 0x7D,    // Down
        0xF012 => 0x7B,    // Left
        0xF013 => 0x7C,    // Right
        // Modifiers
        0xF020 => 0x38,    // Shift
        0xF021 => 0x3B,    // Control
        0xF022 => 0x3A,    // Option/Alt
        0xF023 => 0x37,    // Command/Super
        // Navigation
        0xF030 => 0x73,    // Home
        0xF031 => 0x77,    // End
        0xF032 => 0x74,    // PageUp
        0xF033 => 0x79,    // PageDown
        // Punctuation
        b',' => 0x2B,
        b'.' => 0x2F,
        b'/' => 0x2C,
        b';' => 0x29,
        b'\'' => 0x27,
        b'[' => 0x21,
        b']' => 0x1E,
        b'\\' => 0x2A,
        b'-' => 0x1B,
        b'=' => 0x18,
        b'`' => 0x32,
        // F-keys
        0xF101 => 0x7A,
        0xF102 => 0x78,
        0xF103 => 0x63,
        0xF104 => 0x76,
        0xF105 => 0x60,
        0xF106 => 0x61,
        0xF107 => 0x62,
        0xF108 => 0x64,
        0xF109 => 0x65,
        0xF10A => 0x6D,
        0xF10B => 0x67,
        0xF10C => 0x6F,
        _ => return None,
    })
}

#[cfg(not(target_os = "macos"))]
fn replay_event(event: &InputEvent) {
    // On non-macOS, just log — this crate is for the Mac anyway
    let _ = event;
}
