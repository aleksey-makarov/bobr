use nickel_lang::{Context, Error, ErrorFormat};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::{env, fs, io};

const RUNTIME: &str = include_str!("../runtime.ncl");

pub(crate) struct Config {
    entry: PathBuf,
    values: PathBuf,
    work_dir: PathBuf,
}

#[derive(Deserialize)]
struct Output {
    path: PathBuf,
    content: String,
}

impl Config {
    pub(crate) fn new(entry: &Path, work_dir: Option<&Path>) -> Result<Self, String> {
        let launch_dir = env::current_dir().map_err(|error| error.to_string())?;
        let entry = launch_dir.join(entry);
        let work_dir = match work_dir {
            Some(path) => launch_dir.join(path),
            None => launch_dir,
        };
        Ok(Self {
            values: entry.with_extension("values.toml"),
            entry,
            work_dir,
        })
    }

    fn invocation(&self, definitions: &Value, expression: &str) -> Result<String, String> {
        let defaults = json!({
            "work_dir": path_string(&self.work_dir)?,
            "entry_path": path_string(&self.entry)?,
        });
        Ok(format!(
            "let runtime = ({RUNTIME}) in \
             let result = (import {}).evaluate (runtime.with_defaults {} {}) in {expression}",
            nickel_path(&self.entry)?,
            json_expression(&defaults),
            json_expression(definitions),
        ))
    }

    pub(crate) fn load(&self) -> Result<Value, String> {
        match fs::metadata(&self.values) {
            Ok(_) => {
                let expression = format!("(import {} as 'Toml)", nickel_path(&self.values)?);
                parse_json(&evaluate_json(&expression)?)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(json!({})),
            Err(error) => Err(format!("{}: {error}", self.values.display())),
        }
    }

    pub(crate) fn evaluate(&self, definitions: &Value) -> Result<String, String> {
        evaluate_json(&self.invocation(definitions, "result.options")?)
    }

    pub(crate) fn save_and_generate(
        &self,
        definitions: &Value,
        profile_changed: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let outputs: Vec<Output> = serde_json::from_str(&evaluate_json(
            &self.invocation(definitions, "runtime.plan result")?,
        )?)
        .map_err(|error| error.to_string())?;
        let entry = destination(&self.entry)?;
        let profile = destination(&self.values)?;
        let mut files = Vec::<Output>::new();
        for output in outputs {
            let path = destination(&output.path)?;
            if [&entry, &profile]
                .into_iter()
                .chain(files.iter().map(|file| &file.path))
                .any(|other| path.starts_with(other) || other.starts_with(&path))
            {
                return Err(format!("Conflicting destination: {}", path.display()));
            }
            files.push(Output {
                path,
                content: output.content,
            });
        }
        if entry == profile {
            return Err(format!(
                "Profile points to the entry file: {}",
                profile.display()
            ));
        }
        if profile_changed {
            let mut context = context();
            let value = context
                .eval_deep_for_export(&json_expression(definitions))
                .map_err(nickel_error)?;
            files.push(Output {
                path: profile,
                content: context.expr_to_toml(&value).map_err(nickel_error)?,
            });
        }

        let staged = files
            .into_iter()
            .map(stage)
            .collect::<Result<Vec<_>, _>>()?;
        let mut written = Vec::<PathBuf>::new();
        for (path, temporary) in staged {
            if let Err(error) = temporary.persist(&path) {
                return Err(format!(
                    "{}: {}\nAlready written: {}",
                    path.display(),
                    error.error,
                    written
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
            written.push(path);
        }
        Ok(written)
    }
}

fn destination(path: &Path) -> Result<PathBuf, String> {
    for ancestor in path.ancestors() {
        match fs::canonicalize(ancestor) {
            Ok(mut resolved) => {
                let suffix = path
                    .strip_prefix(ancestor)
                    .expect("path starts at ancestor");
                for component in suffix.components() {
                    match component {
                        Component::ParentDir => {
                            resolved.pop();
                        }
                        Component::Normal(name) => resolved.push(name),
                        _ => {}
                    }
                }
                if resolved.is_dir() {
                    return Err(format!(
                        "Destination is a directory: {}",
                        resolved.display()
                    ));
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", ancestor.display())),
        }
    }
    Err(format!("Cannot resolve path: {}", path.display()))
}

fn stage(output: Output) -> Result<(PathBuf, tempfile::NamedTempFile), String> {
    let parent = output
        .path
        .parent()
        .expect("absolute file path has a parent");
    let write = || -> io::Result<_> {
        fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(output.content.as_bytes())?;
        Ok(temporary)
    };
    let temporary = write().map_err(|error| format!("{}: {error}", output.path.display()))?;
    Ok((output.path, temporary))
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
    path_string(path).map(nickel_string)
}

fn path_string(path: &Path) -> Result<&str, String> {
    path.to_str()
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
