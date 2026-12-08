//! Rusty Turing Screen - core logic. No UI dependencies.
//!
//! Target hardware (detected at runtime, never hardcoded to a COM number):
//! Turing Smart Screen 3.5", 320x480, USB VID 1A86 / PID 5722,
//! serial USB35INCHIPSV2, silent Rev A ("Variant 1") protocol.

/// Display width in portrait orientation, in device pixels.
pub const DISPLAY_WIDTH: u32 = 320;
/// Display height in portrait orientation, in device pixels.
pub const DISPLAY_HEIGHT: u32 = 480;

/// QinHeng Electronics VID of the screen's USB-serial bridge.
pub const SCREEN_VID: u16 = 0x1A86;
/// Product ID of the 3.5" Turing Smart Screen.
pub const SCREEN_PID: u16 = 0x5722;
/// USB serial number burned into the device (follows it across USB ports).
pub const SCREEN_SERIAL: &str = "USB35INCHIPSV2";

pub mod device;
pub mod dynamic;
pub mod fonts;
pub mod geometry;
pub mod images;
pub mod project;
pub mod protocol;
pub mod recent;
pub mod render;
pub mod runtime;
pub mod sensors;
pub mod presence;

pub use device::{detect, matches_device, DetectedDevice};

/// Stable identity string used in settings and logs. Never store a COM port name.
pub fn device_fingerprint() -> String {
    format!("VID_{SCREEN_VID:04X}&PID_{SCREEN_PID:04X}\\{SCREEN_SERIAL}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_uses_usb_identity_not_com_port() {
        assert_eq!(device_fingerprint(), "VID_1A86&PID_5722\\USB35INCHIPSV2");
        assert_eq!((DISPLAY_WIDTH, DISPLAY_HEIGHT), (320, 480));
    }
}
