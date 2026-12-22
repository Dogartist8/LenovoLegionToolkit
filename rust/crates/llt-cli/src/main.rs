use std::process::ExitCode;

use clap::{ArgGroup, Parser, Subcommand};
use llt_core::{
    battery, feature, keyboard_app,
    lighting::{self, Lighting},
    machine::Machine,
    rgb,
    sensors::Sensors,
    Error, Result,
};

/// Controls Lenovo Legion laptops directly. Most commands need an administrator terminal.
#[derive(Parser)]
#[command(name = "llt-rs", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the laptop model
    Info,
    /// Show battery details
    Battery,
    /// Show temperatures and fan speeds
    Sensors,
    /// Control features
    #[command(alias = "f", arg_required_else_help = true)]
    Feature {
        /// List available features
        #[arg(short, long)]
        list: bool,
        #[command(subcommand)]
        command: Option<FeatureCommand>,
    },
    /// Control the 4-zone RGB preset (0 is off)
    #[command(alias = "r")]
    Rgb {
        #[command(subcommand)]
        command: RgbCommand,
    },
    /// Open the L5P-Keyboard-RGB effects app
    KeyboardEffects,
}

#[derive(Subcommand)]
enum FeatureCommand {
    /// Get value of a feature
    #[command(alias = "g")]
    Get { name: String },
    /// Set value of a feature
    #[command(alias = "s", group(ArgGroup::new("action").required(true)))]
    Set {
        name: String,
        #[arg(group = "action")]
        value: Option<String>,
        /// List available values
        #[arg(short, long, group = "action")]
        list: bool,
    },
}

#[derive(Subcommand)]
enum RgbCommand {
    /// Get current preset
    #[command(alias = "g")]
    Get,
    /// Set current preset
    #[command(alias = "s")]
    Set { preset: usize },
    /// List presets by number
    #[command(alias = "l")]
    List,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Info => {
            let m = Machine::identity()?;
            println!("Vendor:     {}", m.vendor);
            println!("Model:      {}", m.model);
            println!("Type:       {}", m.machine_type);
            println!("Series:     {:?}, generation {}", m.series, m.generation);
            println!("BIOS:       {}", m.bios);
            println!(
                "4-zone RGB: {}",
                if rgb::is_supported() { "yes" } else { "no" }
            );
        }
        Command::Battery => {
            let b = battery::read()?;
            println!(
                "Charge:      {}% ({})",
                b.percent,
                if b.on_ac { "plugged in" } else { "on battery" }
            );
            if let Some(rate) = b.rate_mw {
                println!("Rate:        {:.1} W", f64::from(rate) / 1000.0);
            }
            println!(
                "Capacity:    {:.1} of {:.1} Wh",
                wh(b.charge_mwh),
                wh(b.full_charge_mwh)
            );
            if let Some(health) = b.health() {
                println!("Health:      {health:.1}% of {:.1} Wh", wh(b.design_mwh));
            }
            println!("Cycles:      {}", b.cycles);
            if let Some(t) = b.temperature_c {
                println!("Temperature: {t:.1} °C");
            }
            if let Some((y, m, d)) = b.manufactured {
                println!("Made:        {y}-{m:02}-{d:02}");
            }
        }
        Command::Sensors => {
            let r = Sensors::detect()?.read();
            for (name, value) in [
                ("CPU", r.cpu_temperature),
                ("GPU", r.gpu_temperature),
                ("Motherboard", r.motherboard_temperature),
            ] {
                if let Some(v) = value {
                    println!("{name}: {v} °C");
                }
            }
            for fan in r.fans {
                let show = |v: Option<i32>| v.map_or("?".into(), |v| v.to_string());
                println!(
                    "{}: {} of {} rpm",
                    fan.name,
                    show(fan.rpm),
                    show(fan.max_rpm)
                );
            }
        }
        Command::Feature { list, command } => match command {
            Some(FeatureCommand::Get { name }) => println!("{}", feature::find(&name)?.get()?.name),
            Some(FeatureCommand::Set {
                name, list: true, ..
            }) => {
                for state in feature::find(&name)?.states()? {
                    println!("{}", state.name);
                }
            }
            Some(FeatureCommand::Set { name, value, .. }) => {
                feature::find(&name)?.set(&value.unwrap_or_default())?;
            }
            None if list => {
                let (features, needs_admin) = feature::supported()?;
                for f in features {
                    println!("{}", f.name);
                }
                if needs_admin {
                    eprintln!("note: run as administrator to see all features");
                }
            }
            None => {
                return Err(Error::Other(
                    "get, set or --list should be specified".into(),
                ))
            }
        },
        Command::Rgb {
            command: RgbCommand::Get,
        } => {
            println!("{}", Lighting::load()?.selected.map_or(0, |i| i + 1));
        }
        Command::Rgb {
            command: RgbCommand::Set { preset },
        } => lighting::select(preset)?,
        Command::Rgb {
            command: RgbCommand::List,
        } => {
            for (i, preset) in Lighting::load()?.presets.iter().enumerate() {
                println!("{} {}", i + 1, preset.name);
            }
        }
        Command::KeyboardEffects => keyboard_app::launch()?,
    }
    Ok(())
}

fn wh(mwh: u32) -> f64 {
    f64::from(mwh) / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn arguments_are_valid() {
        Cli::command().debug_assert();
        let ok = |args: &str| Cli::try_parse_from(args.split(' ')).is_ok();
        // Same forms as the C# command line.
        assert!(ok("llt feature --list"));
        assert!(ok("llt f get power-mode"));
        assert!(ok("llt feature set power-mode Quiet"));
        assert!(ok("llt feature set power-mode --list"));
        assert!(!ok("llt feature set power-mode"));
        assert!(ok("llt rgb set 4"));
        assert!(ok("llt rgb set 12"));
        assert!(!ok("llt rgb set -1"));
    }
}
