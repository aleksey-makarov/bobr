//! Terminal configuration editor and file generator for Nickel projects.

mod config;
mod ui;

use clap::Parser;
use config::Config;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Edit a Nickel configuration and generate its files")]
struct Args {
    #[arg(value_name = "ENTRY.ncl", value_parser = parse_entry)]
    entry: PathBuf,
    #[arg(long, value_name = "DIR", help = "Initial profile working directory")]
    work_dir: Option<PathBuf>,
}

fn parse_entry(entry: &str) -> Result<PathBuf, &'static str> {
    let path = Path::new(entry);
    if path.extension().and_then(|extension| extension.to_str()) == Some("ncl") {
        Ok(path.to_owned())
    } else {
        Err("entry must be a .ncl file")
    }
}

fn run(args: Args) -> Result<(), String> {
    let config = Config::new(&args.entry, args.work_dir.as_deref())?;
    for path in ui::run(config, &args.entry.to_string_lossy())? {
        println!("Wrote {}", path.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bobr-config: {error}");
            ExitCode::FAILURE
        }
    }
}
