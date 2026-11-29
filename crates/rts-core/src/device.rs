//! USB detection of the one supported screen.
//!
//! Identity comes from the USB hardware (VID/PID/serial), never from a COM
//! number or a localized friendly name. Windows reassigns COM ports whenever
//! the cable is moved, but the USB serial number follows the device.

use serde::Serialize;
use serialport::{SerialPortInfo, SerialPortType};

use crate::{
    device_fingerprint, DISPLAY_HEIGHT, DISPLAY_WIDTH, SCREEN_PID, SCREEN_SERIAL, SCREEN_VID,
};

/// A located 3.5" screen. The `port` is only valid until the device is unplugged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedDevice {
    /// Current COM port, e.g. `COM3`. Do not persist this value.
    pub port: String,
    pub vid: u16,
    pub pid: u16,
    /// Stable USB serial number, e.g. `USB35INCHIPSV2`.
    pub serial: Option<String>,
    /// Stable identity string for logs and settings.
    pub fingerprint: String,
    pub width: u32,
    pub height: u32,
}

/// Pure matcher, separated from enumeration so it can be unit-tested.
///
/// VID/PID `1A86:5722` is shared by several visually similar screens, so when
/// Windows exposes a serial number it must match too. If a driver omits the
/// serial, VID/PID alone is the best available evidence.
pub fn matches_device(vid: u16, pid: u16, serial: Option<&str>) -> bool {
    let ids_match = vid == SCREEN_VID && pid == SCREEN_PID;
    match serial {
        Some(serial) => ids_match && serial == SCREEN_SERIAL,
        None => ids_match,
    }
}

fn from_port(info: &SerialPortInfo) -> Option<DetectedDevice> {
    let SerialPortType::UsbPort(usb) = &info.port_type else {
        return None;
    };

    if !matches_device(usb.vid, usb.pid, usb.serial_number.as_deref()) {
        return None;
    }

    Some(DetectedDevice {
        port: info.port_name.clone(),
        vid: usb.vid,
        pid: usb.pid,
        serial: usb.serial_number.clone(),
        fingerprint: device_fingerprint(),
        width: DISPLAY_WIDTH,
        height: DISPLAY_HEIGHT,
    })
}

/// Enumerates all serial ports and returns the first matching screen, if any.
///
/// No HELLO probe is sent: this model is silent and always speaks the classic
/// Rev A protocol. Enumeration alone is sufficient and safe.
pub fn detect() -> Result<Option<DetectedDevice>, String> {
    let ports = serialport::available_ports()
        .map_err(|error| format!("cannot enumerate serial ports: {error}"))?;
    Ok(ports.iter().find_map(from_port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_by_vid_and_pid() {
        assert!(matches_device(0x1A86, 0x5722, None));
    }

    #[test]
    fn requires_serial_when_present() {
        assert!(matches_device(0x1A86, 0x5722, Some("USB35INCHIPSV2")));
        assert!(!matches_device(0x0000, 0x0000, Some("USB35INCHIPSV2")));
    }

    #[test]
    fn falls_back_to_ids_when_serial_missing() {
        assert!(matches_device(0x1A86, 0x5722, None));
    }

    #[test]
    fn rejects_other_hardware() {
        assert!(!matches_device(0x0403, 0x6001, Some("FTDI")));
        assert!(!matches_device(0x1A86, 0x7523, Some("USB35INCHIPS")));
        assert!(!matches_device(0x1A86, 0x5722, Some("2017-2-25")));
        assert!(!matches_device(0x1A86, 0x5722, Some("OTHERSERIAL")));
    }

    #[test]
    fn detected_device_has_fixed_geometry() {
        let device = DetectedDevice {
            port: "COM3".into(),
            vid: 0x1A86,
            pid: 0x5722,
            serial: Some("USB35INCHIPSV2".into()),
            fingerprint: device_fingerprint(),
            width: DISPLAY_WIDTH,
            height: DISPLAY_HEIGHT,
        };
        assert_eq!((device.width, device.height), (320, 480));
        assert!(!device.fingerprint.contains("COM3"));
    }
}
