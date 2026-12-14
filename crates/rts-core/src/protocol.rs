//! Classic Rev A ("Variant 1") protocol of the 3.5" Turing Smart Screen.
//!
//! Verified facts: 6-byte commands with inclusive 10-bit endpoints,
//! little-endian RGB565 pixel stream in 2560-byte chunks, ~20 ms quiet time
//! after a bitmap, hardware RTS/CTS flow control. The screen never answers
//! HELLO, so no handshake is performed here.

use std::sync::mpsc::{self, SyncSender};
use std::sync::{mpsc::Receiver, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serialport::{DataBits, FlowControl, Parity, StopBits};

use crate::{DISPLAY_HEIGHT, DISPLAY_WIDTH};

/// Serial settings used by every known 3.5" Turing screen.
pub const BAUD_RATE: u32 = 115200;
/// Bytes transferred per write: `display_width * 8` (the Python driver's chunk).
pub const CHUNK_BYTES: usize = DISPLAY_WIDTH as usize * 8;
/// Same limit expressed in RGB565 pixels.
pub const CHUNK_PIXELS: usize = CHUNK_BYTES / 2;
/// Required quiet time between a bitmap transfer and the next command.
pub const COOLDOWN: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Reset = 101,
    Clear = 102,
    ToBlack = 103,
    ScreenOff = 108,
    ScreenOn = 109,
    SetBrightness = 110,
    SetOrientation = 121,
    DisplayBitmap = 197,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Portrait = 0,
    ReversePortrait = 1,
    Landscape = 2,
    ReverseLandscape = 3,
}

/// Endpoints are 10-bit values in the wire format.
fn clamp10(value: u16) -> u16 {
    value.min(1023)
}

/// Packs a command. `x1`/`y1` are **inclusive** endpoints.
pub fn encode_command(x0: u16, y0: u16, x1: u16, y1: u16, cmd: Command) -> [u8; 6] {
    let x0 = clamp10(x0);
    let y0 = clamp10(y0);
    let x1 = clamp10(x1);
    let y1 = clamp10(y1);

    [
        (x0 >> 2) as u8,
        (((x0 & 3) << 6) | (y0 >> 4)) as u8,
        (((y0 & 15) << 4) | (x1 >> 6)) as u8,
        (((x1 & 63) << 2) | (y1 >> 8)) as u8,
        (y1 & 0xFF) as u8,
        cmd as u8,
    ]
}

/// 16-byte orientation packet: standard header plus geometry payload.
pub fn encode_orientation(orientation: Orientation, width: u16, height: u16) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[..6].copy_from_slice(&encode_command(0, 0, 0, 0, Command::SetOrientation));
    bytes[6] = orientation as u8 + 100;
    bytes[7] = (width >> 8) as u8;
    bytes[8] = width as u8;
    bytes[9] = (height >> 8) as u8;
    bytes[10] = height as u8;
    bytes
}

/// Display brightness is inverted: 0 = brightest, 255 = darkest.
pub fn brightness_level(percent: u8) -> u8 {
    let percent = percent.min(100) as f32;
    // Python does int(255 - (percent / 100 * 255)): truncate AFTER subtracting.
    let inverted = 255.0 - (percent / 100.0 * 255.0);
    inverted.clamp(0.0, 255.0) as u8
}

/// Packs three 8-bit channels into a little-endian RGB565 word.
pub fn rgb565(red: u8, green: u8, blue: u8) -> u16 {
    (((red as u16) >> 3) << 11) | (((green as u16) >> 2) << 5) | ((blue as u16) >> 3)
}

enum JobKind {
    Command([u8; 6]),
    Data(Vec<u8>),
    /// One command header + its full RGB565 pixel payload, streamed in
    /// `CHUNK_BYTES` chunks inside the writer thread without per-chunk channels.
    Bitmap { header: [u8; 6], pixels: Vec<u16> },
}

struct Job {
    kind: JobKind,
    ack: SyncSender<Result<(), String>>,
}

fn writer_loop(port: String, rx: Receiver<Job>) {
    let mut serial = match serialport::new(&port, BAUD_RATE)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::Hardware)
        .timeout(Duration::from_secs(2))
        .open()
    {
        Ok(serial) => serial,
        Err(error) => {
            // Every waiting caller gets the same failure instead of hanging.
            while let Ok(job) = rx.recv() {
                let _ = job.ack.send(Err(format!("cannot open {port}: {error}")));
            }
            return;
        }
    };

    let mut last_data: Option<Instant> = None;
    let mut chunk_buf = [0u8; CHUNK_BYTES];
    while let Ok(job) = rx.recv() {
        let result = match job.kind {
            JobKind::Command(bytes) => {
                if let Some(time) = last_data {
                    let elapsed = time.elapsed();
                    if elapsed < COOLDOWN {
                        thread::sleep(COOLDOWN - elapsed);
                    }
                }
                serial.write_all(&bytes).map_err(|error| error.to_string())
            }
            JobKind::Data(bytes) => match serial.write_all(&bytes) {
                Ok(()) => {
                    last_data = Some(Instant::now());
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            },
            JobKind::Bitmap { header, pixels } => {
                if let Some(time) = last_data {
                    let elapsed = time.elapsed();
                    if elapsed < COOLDOWN {
                        thread::sleep(COOLDOWN - elapsed);
                    }
                }
                let mut write_result = serial.write_all(&header).map_err(|error| error.to_string());
                if write_result.is_ok() {
                    for chunk in pixels.chunks(CHUNK_PIXELS) {
                        let byte_len = chunk.len() * 2;
                        for (i, &pixel) in chunk.iter().enumerate() {
                            let le = pixel.to_le_bytes();
                            chunk_buf[i * 2] = le[0];
                            chunk_buf[i * 2 + 1] = le[1];
                        }
                        if let Err(error) = serial.write_all(&chunk_buf[..byte_len]) {
                            write_result = Err(error.to_string());
                            break;
                        }
                    }
                    if write_result.is_ok() {
                        last_data = Some(Instant::now());
                    }
                }
                write_result
            }
        };
        let _ = job.ack.send(result);
    }
}

/// A connected screen. All writes go through one worker thread; the `gate`
/// mutex keeps a command and its pixel stream in a single transaction.
pub struct Screen {
    jobs: mpsc::Sender<Job>,
    gate: Arc<Mutex<()>>,
    _worker: JoinHandle<()>,
}

impl Screen {
    pub fn open(port: &str) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let owned_port = port.to_owned();
        let worker = thread::spawn(move || writer_loop(owned_port, rx));

        // Prove the port can be opened before returning a usable handle.
        let probe = Self {
            jobs: tx,
            gate: Arc::new(Mutex::new(())),
            _worker: worker,
        };
        probe.command(Command::ScreenOn, 0, 0, 0, 0)?;
        Ok(probe)
    }

    fn submit(&self, kind: JobKind) -> Result<(), String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.jobs
            .send(Job { kind, ack: ack_tx })
            .map_err(|_| "serial writer stopped".to_owned())?;
        ack_rx
            .recv()
            .map_err(|_| "serial writer stopped".to_owned())?
    }

    /// Sends a 6-byte command with optional x/y payload.
    pub fn command(&self, cmd: Command, x: u16, y: u16, ex: u16, ey: u16) -> Result<(), String> {
        let _guard = self.gate.lock().map_err(|_| "writer gate poisoned".to_owned())?;
        self.submit(JobKind::Command(encode_command(x, y, ex, ey, cmd)))
    }

    pub fn clear(&self) -> Result<(), String> {
        self.command(Command::Clear, 0, 0, 0, 0)
    }

    pub fn screen_on(&self) -> Result<(), String> {
        self.command(Command::ScreenOn, 0, 0, 0, 0)
    }

    pub fn screen_off(&self) -> Result<(), String> {
        self.command(Command::ScreenOff, 0, 0, 0, 0)
    }

    pub fn set_brightness(&self, percent: u8) -> Result<(), String> {
        self.command(Command::SetBrightness, brightness_level(percent) as u16, 0, 0, 0)
    }

    pub fn set_orientation(&self, orientation: Orientation) -> Result<(), String> {
        let _guard = self.gate.lock().map_err(|_| "writer gate poisoned".to_owned())?;
        let packet = encode_orientation(orientation, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16);
        self.submit(JobKind::Data(packet.to_vec()))
    }

    /// Sends a rectangle of RGB565 pixels (row-major, inclusive bounds).
    pub fn send_region(
        &self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u16],
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("region must be non-empty".to_owned());
        }
        let expected = width as usize * height as usize;
        if pixels.len() < expected {
            return Err(format!("not enough pixels: got {}, need {expected}", pixels.len()));
        }
        let x1 = x.saturating_add(width - 1);
        let y1 = y.saturating_add(height - 1);

        let _guard = self.gate.lock().map_err(|_| "writer gate poisoned".to_owned())?;
        let header = encode_command(x, y, x1, y1, Command::DisplayBitmap);
        self.submit(JobKind::Bitmap {
            header,
            pixels: pixels[..expected].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_screen_bitmap_header_matches_reference() {
        assert_eq!(
            encode_command(0, 0, 319, 479, Command::DisplayBitmap),
            [0x00, 0x00, 0x04, 0xFD, 0xDF, 0xC5]
        );
    }

    #[test]
    fn simple_commands_are_just_the_command_byte() {
        assert_eq!(encode_command(0, 0, 0, 0, Command::Clear), [0, 0, 0, 0, 0, 102]);
        assert_eq!(encode_command(0, 0, 0, 0, Command::ScreenOn), [0, 0, 0, 0, 0, 109]);
    }

    #[test]
    fn brightness_is_inverted() {
        assert_eq!(brightness_level(100), 0);
        assert_eq!(brightness_level(0), 255);
        // Python: int(255 - 127.5) == 127
        assert_eq!(brightness_level(50), 127);
        assert_eq!(
            encode_command(brightness_level(100) as u16, 0, 0, 0, Command::SetBrightness),
            [0, 0, 0, 0, 0, 110]
        );
        assert_eq!(
            encode_command(brightness_level(0) as u16, 0, 0, 0, Command::SetBrightness),
            [63, 192, 0, 0, 0, 110]
        );
    }

    #[test]
    fn orientation_packet_uses_big_endian_geometry() {
        assert_eq!(
            encode_orientation(Orientation::Portrait, 320, 480),
            [0, 0, 0, 0, 0, 121, 100, 1, 64, 1, 224, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn rgb565_packs_channels() {
        assert_eq!(rgb565(255, 0, 0), 0xF800);
        assert_eq!(rgb565(0, 255, 0), 0x07E0);
        assert_eq!(rgb565(0, 0, 255), 0x001F);
        assert_eq!(rgb565(255, 255, 255), 0xFFFF);
    }

    #[test]
    fn chunks_are_2560_bytes() {
        assert_eq!(CHUNK_PIXELS * 2, 2560);
    }
}
