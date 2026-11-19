mod config;
mod ui;

use clap::Parser;
use config::Config;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Edit or export a Nickel configuration")]
struct Args {
    /// Print the resolved configuration as JSON.
    #[arg(long)]
    export: bool,

    #[arg(value_name = "ENTRY.ncl")]
    entry: PathBuf,
}

fn run(args: Args) -> Result<(), String> {
    let config = Config::new(&args.entry)?;
    if args.export {
        println!("{}", config.export()?);
        Ok(())
    } else {
        ui::run(config, &args.entry.to_string_lossy())
    }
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
