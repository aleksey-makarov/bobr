use nickel_lang::{Context, Error, ErrorFormat};
use serde_json::Value;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub struct Config {
    entry: String,
    values: PathBuf,
}

impl Config {
    pub fn new(entry: &Path) -> Result<Self, String> {
        if entry.extension().and_then(|ext| ext.to_str()) != Some("ncl") {
            return Err("entry must be a .ncl file".into());
        }
        let entry = std::path::absolute(entry).map_err(|error| error.to_string())?;
        Ok(Self {
            entry: nickel_path(&entry)?,
            values: entry.with_extension("toml"),
        })
    }

    fn saved_definitions(&self) -> Result<String, String> {
        match fs::metadata(&self.values) {
            Ok(_) => Ok(format!("(import {} as 'Toml)", nickel_path(&self.values)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok("{}".into()),
            Err(error) => Err(format!("{}: {error}", self.values.display())),
        }
    }

    fn invocation(&self, definitions: &str) -> String {
        format!("(import {}).evaluate {definitions}", self.entry)
    }

    pub fn export(&self) -> Result<String, String> {
        let invocation = self.invocation(&self.saved_definitions()?);
        evaluate_json(&format!("({invocation}).config"))
    }

    pub fn load(&self) -> Result<Value, String> {
        parse_json(&evaluate_json(&self.saved_definitions()?)?)
    }

    pub fn evaluate(&self, definitions: &Value) -> Result<String, String> {
        evaluate_json(&self.invocation(&json_expression(definitions)))
    }

    pub fn save(&self, definitions: &Value) -> Result<(), String> {
        let mut context = context();
        let value = context
            .eval_deep_for_export(&json_expression(definitions))
            .map_err(nickel_error)?;
        let toml = context.expr_to_toml(&value).map_err(nickel_error)?;
        let directory = self.values.parent().expect("absolute path has a parent");
        let write = || -> io::Result<()> {
            let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
            temporary.write_all(toml.as_bytes())?;
            temporary.persist(&self.values)?;
            Ok(())
        };
        write().map_err(|error| format!("{}: {error}", self.values.display()))
    }
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

fn json_expression(value: &Value) -> String {
    format!(
        "(std.deserialize 'Json {})",
        nickel_string(&value.to_string())
    )
}

fn nickel_path(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(nickel_string)
        .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))
}

fn nickel_string(value: &str) -> String {
    let mut literal = String::from("\"");
    for character in value.chars() {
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
    literal
}

fn nickel_error(error: Error) -> String {
    let mut diagnostic = Vec::new();
    match error.format(&mut diagnostic, ErrorFormat::Text) {
        Ok(()) => String::from_utf8_lossy(&diagnostic).trim_end().to_owned(),
        Err(_) => format!("{error:?}"),
    }
}

fn context() -> Context {
    let import_paths = env::var_os("NICKEL_IMPORT_PATH")
        .map(|paths| {
            env::split_paths(&paths)
                .map(PathBuf::into_os_string)
                .collect()
        })
        .unwrap_or_default();
    Context::new().with_added_import_paths(import_paths)
}

fn evaluate_json(expression: &str) -> Result<String, String> {
    let mut context = context();
    let value = context
        .eval_deep_for_export(expression)
        .map_err(nickel_error)?;
    context.expr_to_json(&value).map_err(nickel_error)
}
