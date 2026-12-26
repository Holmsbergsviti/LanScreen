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
        CGEvent, CGEventTapLocation, CGEventType, CGMouseButton,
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
            // core-graphics 0.24 lacks scroll event helpers, use raw FFI
            extern "C" {
                fn CGEventCreateScrollWheelEvent(
                    source: *const std::ffi::c_void,
                    units: u32,
                    wheel_count: u32,
                    wheel1: i32,
                    wheel2: i32,
                ) -> *mut std::ffi::c_void;
                fn CGEventPost(tap: u32, event: *const std::ffi::c_void);
                fn CFRelease(cf: *const std::ffi::c_void);
            }
            unsafe {
                // units=0 → kCGScrollEventUnitPixel
                let ev = CGEventCreateScrollWheelEvent(
                    std::ptr::null(), 0, 2, *dy as i32, *dx as i32,
                );
                if !ev.is_null() {
                    CGEventPost(0, ev); // tap 0 = HID
                    CFRelease(ev);
                }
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
        0x41 => 0x00, // A
        0x53 => 0x01, // S
        0x44 => 0x02, // D
        0x46 => 0x03, // F
        0x48 => 0x04, // H
        0x47 => 0x05, // G
        0x5A => 0x06, // Z
        0x58 => 0x07, // X
        0x43 => 0x08, // C
        0x56 => 0x09, // V
        0x42 => 0x0B, // B
        0x51 => 0x0C, // Q
        0x57 => 0x0D, // W
        0x45 => 0x0E, // E
        0x52 => 0x0F, // R
        0x59 => 0x10, // Y
        0x54 => 0x11, // T
        0x4F => 0x1F, // O
        0x55 => 0x20, // U
        0x49 => 0x22, // I
        0x50 => 0x23, // P
        0x4C => 0x25, // L
        0x4A => 0x26, // J
        0x4B => 0x28, // K
        0x4E => 0x2D, // N
        0x4D => 0x2E, // M
        // Numbers
        0x31 => 0x12, // 1
        0x32 => 0x13, // 2
        0x33 => 0x14, // 3
        0x34 => 0x15, // 4
        0x35 => 0x17, // 5
        0x36 => 0x16, // 6
        0x37 => 0x1A, // 7
        0x38 => 0x1C, // 8
        0x39 => 0x19, // 9
        0x30 => 0x1D, // 0
        // Special
        0x20 => 0x31,      // Space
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
        0x2C => 0x2B, // ,
        0x2E => 0x2F, // .
        0x2F => 0x2C, // /
        0x3B => 0x29, // ;
        0x27 => 0x27, // '
        0x5B => 0x21, // [
        0x5D => 0x1E, // ]
        0x5C => 0x2A, // backslash
        0x2D => 0x1B, // -
        0x3D => 0x18, // =
        0x60 => 0x32, // `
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
