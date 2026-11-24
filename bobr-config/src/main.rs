mod config;
mod ui;

use clap::Parser;
use config::Config;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Edit a Nickel configuration and generate its files")]
struct Args {
    #[arg(value_name = "ENTRY.ncl")]
    entry: PathBuf,
}

fn run(args: Args) -> Result<(), String> {
    let config = Config::new(&args.entry)?;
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
