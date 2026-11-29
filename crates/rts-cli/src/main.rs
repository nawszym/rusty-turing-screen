//! Command-line test harness for the device and project pipeline.

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "rts-cli", version, about = "Rusty Turing Screen tooling")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Enumerate USB serial ports and locate the 3.5" screen.
    Detect,
    /// Push a test pattern to the screen.
    TestPattern,
    /// Validate a project.json file.
    Validate { path: String },
    /// Render a project to a 320x480 PNG preview.
    Preview {
        project: String,
        assets: String,
        output: String,
    },
    /// Render a project and push it to the detected screen.
    Deploy { project: String, assets: String },
    /// Print one live AMD sensor snapshot and exit.
    Sensors,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Detect => {
            let device = rts_core::detect()
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            match device {
                Some(device) => println!("{}", serde_json::to_string_pretty(&device)?),
                None => println!(
                    "{{}}\nScreen not found. Looking for {} (any COM port).",
                    rts_core::device_fingerprint()
                ),
            }
        }
        Command::TestPattern => {
            use rts_core::protocol::{rgb565, Screen};

            let device = rts_core::detect()
                .map_err(|error| anyhow::anyhow!("{error}"))?
                .ok_or_else(|| anyhow::anyhow!("screen not found on any COM port"))?;

            let width = rts_core::DISPLAY_WIDTH as usize;
            let height = rts_core::DISPLAY_HEIGHT as usize;
            let bars = [
                (255, 0, 0),
                (255, 255, 0),
                (0, 255, 0),
                (0, 255, 255),
                (0, 0, 255),
                (255, 0, 255),
            ];
            let mut frame = vec![0u16; width * height];
            for y in 0..height {
                for x in 0..width {
                    let (r, g, b) = bars[x * bars.len() / width];
                    frame[y * width + x] = rgb565(r, g, b);
                }
            }

            let screen = Screen::open(&device.port).map_err(|e| anyhow::anyhow!(e))?;
            screen
                .send_region(0, 0, width as u16, height as u16, &frame)
                .map_err(|e| anyhow::anyhow!(e))?;
            println!(
                "sent {} color bars ({} bytes) to {} / {}",
                bars.len(),
                frame.len() * 2,
                device.port,
                device.serial.as_deref().unwrap_or("no-serial")
            );
        }
        Command::Validate { path } => {
            let project = rts_core::project::Project::load(std::path::Path::new(&path))
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            let problems = rts_core::project::validate(&project);
            if problems.is_empty() {
                println!("OK: {path}");
            } else {
                for problem in problems {
                    println!("ERROR: {problem}");
                }
                anyhow::bail!("validation failed");
            }
        }
        Command::Preview { project, assets, output } => {
            let json = std::fs::read_to_string(&project)?;
            rts_core::render::render_project_png(&json, &assets, std::path::Path::new(&output))
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            println!("wrote {output}");
        }
        Command::Sensors => {
            let hub = rts_core::sensors::SensorHub::start();
            std::thread::sleep(std::time::Duration::from_secs(2));
            let snapshot = hub.snapshot();
            let mut values: Vec<&rts_core::sensors::SensorValue> =
                snapshot.values.values().collect();
            values.sort_by(|a, b| a.id.cmp(&b.id));
            println!("{:22} {:>12}  status", "sensor", "value");
            for value in values {
                println!("{:22} {:>12}  {}", value.id, value.display,
                    if value.available { "ok" } else { "N/A" });
            }
        }
        Command::Deploy { project, assets } => {
            use rts_core::protocol::Screen;

            let json = std::fs::read_to_string(&project)?;
            let frame = rts_core::render::render_project(&json, &assets)
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            let device = rts_core::detect()
                .map_err(|error| anyhow::anyhow!("{error}"))?
                .ok_or_else(|| anyhow::anyhow!("screen not found on any COM port"))?;
            let screen = Screen::open(&device.port).map_err(|error| anyhow::anyhow!(error))?;
            screen
                .send_region(0, 0, rts_core::DISPLAY_WIDTH as u16,
                    rts_core::DISPLAY_HEIGHT as u16,
                    &rts_core::render::rotate_to_native(&frame)
                        .map_err(|error| anyhow::anyhow!(error))?)
                .map_err(|error| anyhow::anyhow!(error))?;
            println!("deployed to {} / {}", device.port,
                device.serial.as_deref().unwrap_or("no-serial"));
        }
    }

    Ok(())
}
