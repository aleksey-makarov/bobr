use clap::Parser;
use nickel_lang::{Context, Error, ErrorFormat};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io};

#[derive(Parser)]
#[command(about = "Export a Nickel machine configuration as JSON")]
struct Args {
    #[arg(long, required = true)]
    export: bool,

    #[arg(value_name = "ENTRY.ncl")]
    entry: PathBuf,
}

fn nickel_path(path: &Path) -> Result<String, String> {
    let name = path
        .to_str()
        .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))?;
    let mut literal = String::from("\"");
    for character in name.chars() {
        match character {
            '"' | '\\' | '%' => {
                literal.push('\\');
                literal.push(character);
            }
            c if c.is_ascii_control() => write!(literal, "\\x{:02x}", c as u8).unwrap(),
            c => literal.push(c),
        }
    }
    literal.push('"');
    Ok(literal)
}

fn nickel_error(error: Error) -> String {
    let mut diagnostic = Vec::new();
    match error.format(&mut diagnostic, ErrorFormat::Text) {
        Ok(()) => String::from_utf8_lossy(&diagnostic).trim_end().to_owned(),
        Err(_) => format!("{error:?}"),
    }
}

fn export(entry: &Path) -> Result<String, String> {
    if entry.extension().and_then(|ext| ext.to_str()) != Some("ncl") {
        return Err("entry must be a .ncl file".into());
    }
    let entry = std::path::absolute(entry).map_err(|error| error.to_string())?;
    let values = entry.with_extension("toml");
    let definitions = match fs::metadata(&values) {
        Ok(_) => format!("(import {} as 'Toml)", nickel_path(&values)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => "{}".into(),
        Err(error) => return Err(format!("{}: {error}", values.display())),
    };
    let import_paths = env::var_os("NICKEL_IMPORT_PATH")
        .map(|paths| {
            env::split_paths(&paths)
                .map(PathBuf::into_os_string)
                .collect()
        })
        .unwrap_or_default();
    let mut context = Context::new().with_added_import_paths(import_paths);
    let expression = format!(
        "((import {}).evaluate {definitions}).config",
        nickel_path(&entry)?
    );
    let config = context
        .eval_deep_for_export(&expression)
        .map_err(nickel_error)?;
    context.expr_to_json(&config).map_err(nickel_error)
}

fn main() -> ExitCode {
    let args = Args::parse();
    match export(&args.entry) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bobr-config: {error}");
            ExitCode::FAILURE
        }
    }
}
