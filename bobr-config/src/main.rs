//! Terminal configuration editor and file generator for Nickel projects.

mod config;
mod ui;

use clap::Parser;
use config::Config;
use indicatif::{ProgressBar, ProgressStyle};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const GENERATING: &str = "Generating configuration…";

#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(about = "Edit a Nickel configuration and generate its files")]
struct Args {
    #[arg(value_name = "ENTRY.ncl", value_parser = parse_entry, required_unless_present = "init_lib")]
    entry: Option<PathBuf>,
    #[arg(long, value_name = "DIR", help = "Initial profile working directory")]
    work_dir: Option<PathBuf>,
    #[arg(
        long,
        help = "Generate files from the saved profile without opening the editor"
    )]
    generate: bool,
    #[arg(long, conflicts_with_all = ["entry", "work_dir", "generate"], help = "Create lib/ in the current directory")]
    init_lib: bool,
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
    if args.init_lib {
        return init_library(Path::new("lib"));
    }
    let entry = args.entry.expect("entry is required outside of --init-lib");
    let config = Config::new(&entry, args.work_dir.as_deref())?;
    let paths = if args.generate {
        generate(&config)?
    } else {
        ui::run(config, &entry.to_string_lossy())?
    };
    for path in paths {
        println!("Wrote {}", path.display());
    }
    Ok(())
}

fn generate(config: &Config) -> Result<Vec<PathBuf>, String> {
    let spinner = ProgressBar::new_spinner();
    if !spinner.is_hidden() {
        spinner.set_style(
            ProgressStyle::with_template("{spinner} {msg}  {elapsed}")
                .expect("static generation progress template"),
        );
        spinner.set_message(GENERATING);
        spinner.enable_steady_tick(Duration::from_millis(100));
    }
    let result = config
        .load()
        .and_then(|definitions| config.save_and_generate(&definitions, false));
    spinner.finish_and_clear();
    result
}

fn init_library(directory: &Path) -> Result<(), String> {
    let mut missing = Vec::new();
    for (name, content) in [
        ("module.ncl", include_str!("../lib/module.ncl")),
        ("meta.ncl", include_str!("../lib/meta.ncl")),
        ("option.ncl", include_str!("../lib/option.ncl")),
        ("README.txt", include_str!("../lib/README.txt")),
    ] {
        let path = directory.join(name);
        if !library_file_matches(&path, content)? {
            missing.push((path, content));
        }
    }
    if missing.is_empty() {
        return Ok(());
    }

    fs::create_dir_all(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut staged = Vec::new();
    for (path, content) in missing {
        let mut temporary = tempfile::NamedTempFile::new_in(directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        temporary
            .write_all(content.as_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;
        staged.push((path, content, temporary));
    }
    for (path, content, temporary) in staged {
        match temporary.persist_noclobber(&path) {
            Ok(_) => println!("Wrote {}", path.display()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                if !library_file_matches(&path, content)? {
                    return Err(format!(
                        "{} disappeared during initialization",
                        path.display()
                    ));
                }
            }
            Err(error) => return Err(format!("{}: {}", path.display(), error.error)),
        }
    }
    Ok(())
}

fn library_file_matches(path: &Path, content: &str) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    }
    if !path.is_file() {
        return Err(format!("{}: expected a file", path.display()));
    }
    let existing = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if existing != content.as_bytes() {
        return Err(format!(
            "{} differs from the bundled library",
            path.display()
        ));
    }
    Ok(true)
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
