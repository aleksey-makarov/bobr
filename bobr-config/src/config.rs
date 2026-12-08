use nickel_lang_core::cache::InputFormat;
use nickel_lang_core::error::Error;
use nickel_lang_core::error::report::{ColorOpt, report_as_str};
use nickel_lang_core::eval::value::NickelValue;
use nickel_lang_core::eval::{Closure, cache::CacheImpl};
use nickel_lang_core::program::{Program, ProgramBuilder};
use nickel_lang_core::serialize::{self, ExportFormat};
use nickel_lang_core::term::{BinaryOp, MergePriority, RuntimeContract, UnaryOp, make};
use nickel_lang_core::typ::{Type, TypeF};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::{env, fs, io};

const RUNTIME: &str = include_str!("../runtime.ncl");

pub(crate) type Options = BTreeMap<String, Arc<Node>>;

pub(crate) enum Node {
    Option(OptionSpec),
    OptionalRecord {
        description: String,
        children: Option<Options>,
    },
    Section(Options),
}

pub(crate) struct OptionSpec {
    pub(crate) description: String,
    pub(crate) value: Value,
}

#[derive(Clone)]
pub(crate) struct Config {
    entry: PathBuf,
    values: PathBuf,
    work_dir: PathBuf,
}

#[derive(Deserialize)]
struct Output {
    path: PathBuf,
    content: String,
    executable: bool,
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

    fn invocation(
        &self,
        definitions: &Value,
        expression: &str,
    ) -> Result<Program<CacheImpl>, String> {
        let source = format!(
            "let runtime = ({RUNTIME}) in
             let result = (import {entry}).evaluate {profile}
             in {expression}",
            entry = nickel_path(&self.entry)?,
            profile = nickel_literal(definitions),
        );
        build_program(ProgramBuilder::new().add_source_string(source, "<source>"))
    }

    pub(crate) fn load(&self) -> Result<Value, String> {
        let mut definitions = match fs::metadata(&self.values) {
            Ok(_) => {
                let program = build_program(ProgramBuilder::new().add_path(&self.values))?;
                parse_json(&export(program, ExportFormat::Json)?)?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => json!({}),
            Err(error) => return Err(format!("{}: {error}", self.values.display())),
        };
        let meta = definitions
            .as_object_mut()
            .ok_or("Expected a profile record")?
            .entry("meta")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("Expected a record for profile meta")?;
        let mut changed = false;
        for (name, path) in [("work_dir", &self.work_dir), ("entry_path", &self.entry)] {
            if !meta.contains_key(name) {
                meta.insert(
                    name.to_owned(),
                    Value::String(path_string(path)?.to_owned()),
                );
                changed = true;
            }
        }
        if changed {
            let entry = self
                .entry
                .canonicalize()
                .map_err(|error| format!("{}: {error}", self.entry.display()))?;
            if !entry.is_file() {
                return Err(format!("Entry is not a file: {}", entry.display()));
            }
            let profile = destination(&self.values)?;
            if entry == profile {
                return Err(format!(
                    "Profile points to the entry file: {}",
                    profile.display()
                ));
            }
            let (path, temporary) = stage(profile_output(profile, &definitions)?)?;
            temporary
                .persist(&path)
                .map_err(|error| format!("{}: {}", path.display(), error.error))?;
        }
        Ok(definitions)
    }

    pub(crate) fn evaluate(&self, definitions: &Value) -> Result<Options, String> {
        let mut program = self.invocation(definitions, "result.config")?;
        let config = program
            .eval()
            .map_err(|error| nickel_error(&program, error))?;
        read_options(&mut program, &config)
    }

    pub(crate) fn save_and_generate(
        &self,
        definitions: &Value,
        profile_changed: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let outputs: Vec<Output> = serde_json::from_str(&export(
            self.invocation(definitions, "runtime.plan result")?,
            ExportFormat::Json,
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
            files.push(Output { path, ..output });
        }
        if entry == profile {
            return Err(format!(
                "Profile points to the entry file: {}",
                profile.display()
            ));
        }
        if profile_changed {
            files.push(profile_output(profile, definitions)?);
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

fn read_options(program: &mut Program<CacheImpl>, config: &NickelValue) -> Result<Options, String> {
    let record = config
        .as_record()
        .ok_or("Expected a Nickel configuration record")?;
    let mut options = Options::new();
    let Some(record) = record.into_opt() else {
        return Ok(options);
    };

    for (name, field) in &record.fields {
        let metadata = &field.metadata;
        if metadata.not_exported() || metadata.priority() > &MergePriority::Neutral {
            continue;
        }
        let Some(value) = field.value_with_pending_contracts() else {
            if metadata.opt() {
                continue;
            }
            return Err(format!("Missing value for option `{name}`"));
        };
        let value = program
            .eval_closure(value.into())
            .map_err(|error| nickel_error(program, error.into()))?;
        let node = if let Some(variant) = value.as_enum_variant()
            && matches!(variant.tag.label(), "None" | "Some")
            && is_optional_record(program, &field.pending_contracts)?
        {
            let children = variant
                .arg
                .as_ref()
                .map(|arg| {
                    let record = program
                        .eval_closure(arg.clone().into())
                        .map_err(|error| nickel_error(program, error.into()))?;
                    read_options(program, &record)
                })
                .transpose()
                .map_err(|error| format!("{name}: {error}"))?;
            Node::OptionalRecord {
                description: metadata.doc().unwrap_or_default().to_owned(),
                children,
            }
        } else {
            let is_dictionary = metadata
                .iter_annots()
                .any(|annotation| matches!(annotation.typ.typ, TypeF::Dict { .. }));
            if value.as_record().is_some() && !is_dictionary {
                let children = read_options(program, &value)?;
                if children.is_empty() {
                    continue;
                }
                Node::Section(children)
            } else {
                Node::Option(OptionSpec {
                    description: metadata.doc().unwrap_or_default().to_owned(),
                    value: option_value(program, value)?,
                })
            }
        };
        options.insert(name.label().to_owned(), Arc::new(node));
    }

    Ok(options)
}

fn option_payload_type(typ: &Type) -> Option<Box<Type>> {
    let TypeF::Enum(rows) = &typ.typ else {
        return None;
    };
    if rows.iter().count() == 2 && rows.find_row("None".into())?.0.typ.is_none() {
        rows.find_row("Some".into())?.0.typ
    } else {
        None
    }
}

fn is_optional_record(
    program: &mut Program<CacheImpl>,
    contracts: &[RuntimeContract],
) -> Result<bool, String> {
    for contract in contracts {
        let payload = match &contract.label.typ.typ {
            TypeF::Enum(_) => option_payload_type(&contract.label.typ),
            TypeF::Contract(_) => {
                let evaluated = program
                    .eval_closure(contract.contract.clone().into())
                    .map_err(|error| nickel_error(program, error.into()))?;
                evaluated
                    .as_type()
                    .and_then(|data| option_payload_type(&data.typ))
            }
            _ => None,
        };
        let Some(payload) = payload else {
            continue;
        };
        match payload.typ {
            TypeF::Record(_) => return Ok(true),
            TypeF::Contract(expression) => {
                // A parameterized Option captures its payload contract in the evaluated thunk.
                let mut closure = Closure::from(expression);
                if let Some(thunk) = contract.contract.as_thunk() {
                    closure.env = thunk.get_owned().env;
                }
                let value = program
                    .eval_closure(closure)
                    .map_err(|error| nickel_error(program, error.into()))?;
                if value.as_record().is_some()
                    || value
                        .as_type()
                        .is_some_and(|data| matches!(data.typ.typ, TypeF::Record(_)))
                {
                    return Ok(true);
                }
            }
            _ => (),
        }
    }
    Ok(false)
}

fn option_value(program: &mut Program<CacheImpl>, value: NickelValue) -> Result<Value, String> {
    // Force and serialize this value in the VM that holds its bindings.
    let expression = make::op2(
        BinaryOp::Serialize,
        NickelValue::enum_tag_posless("Json"),
        make::op1(
            UnaryOp::Force {
                ignore_not_exported: true,
            },
            value,
        ),
    );
    let json = program
        .eval_closure(expression.into())
        .map_err(|error| nickel_error(program, error.into()))?;
    parse_json(
        json.as_string()
            .expect("Nickel serializer returns a string")
            .as_str(),
    )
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

fn profile_output(path: PathBuf, definitions: &Value) -> Result<Output, String> {
    let program = build_program(ProgramBuilder::new().add_source_with_format(
        io::Cursor::new(definitions.to_string()),
        "<profile>",
        InputFormat::Json,
    ))?;
    Ok(Output {
        path,
        content: export(program, ExportFormat::Toml)?,
        executable: false,
    })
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
        if output.executable {
            let file = temporary.as_file();
            let mut permissions = file.metadata()?.permissions();
            permissions.set_mode(permissions.mode() | 0o100);
            file.set_permissions(permissions)?;
        }
        Ok(temporary)
    };
    let temporary = write().map_err(|error| format!("{}: {error}", output.path.display()))?;
    Ok((output.path, temporary))
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

// The compiler prepares literal records and arrays for recursive merges.
fn nickel_literal(value: &Value) -> String {
    match value {
        Value::String(text) => nickel_string(text),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(nickel_literal).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(fields) => {
            let fields: Vec<_> = fields
                .iter()
                .map(|(key, value)| format!("{} = {}", nickel_string(key), nickel_literal(value)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
        _ => value.to_string(),
    }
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

fn nickel_error(program: &Program<CacheImpl>, error: Error) -> String {
    report_as_str(&mut program.files(), error, ColorOpt::Never)
        .trim_end()
        .to_owned()
}

fn build_program(builder: ProgramBuilder) -> Result<Program<CacheImpl>, String> {
    let import_paths = env::var_os("NICKEL_IMPORT_PATH");
    builder
        .add_import_paths(import_paths.iter().flat_map(env::split_paths))
        .build::<CacheImpl>()
        .map_err(|error| error.to_string())
}

fn export(mut program: Program<CacheImpl>, format: ExportFormat) -> Result<String, String> {
    let value = program
        .eval_full_for_export()
        .map_err(|error| nickel_error(&program, error))?;
    serialize::validate(format, &value)
        .and_then(|()| serialize::to_string(format, &value))
        .map_err(|error| {
            nickel_error(
                &program,
                error.with_pos_table(program.pos_table().clone()).into(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_sets_execute_permission_only_when_requested() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("project.ncl");
        fs::write(
            &entry,
            r##"
            {
              evaluate = fun definitions => {
                outputs = [
                  {
                    path = "%{definitions.meta.work_dir}/script.sh",
                    format = "text",
                    content = "#!/bin/sh\nexit 0\n",
                    executable = true,
                  },
                  {
                    path = "%{definitions.meta.work_dir}/request.json",
                    format = "json",
                    content = {},
                  },
                ],
              },
            }
        "##,
        )
        .unwrap();
        let config = Config::new(&entry, Some(directory.path())).unwrap();
        let request = directory.path().join("request.json");
        fs::write(&request, "{}").unwrap();
        fs::set_permissions(&request, fs::Permissions::from_mode(0o700)).unwrap();

        config
            .save_and_generate(&config.load().unwrap(), false)
            .unwrap();

        let execute_bits = |path| fs::metadata(path).unwrap().permissions().mode() & 0o111;
        assert_eq!(execute_bits(directory.path().join("script.sh")), 0o100);
        assert_eq!(execute_bits(request), 0);
    }

    #[test]
    fn load_initializes_only_missing_profile_paths() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("project.ncl");
        fs::write(&entry, "{}").unwrap();
        let work_dir = directory.path().join("build");
        let config = Config::new(&entry, Some(&work_dir)).unwrap();
        let initial = config.load().unwrap();
        assert_eq!(
            initial["meta"],
            json!({ "work_dir": work_dir, "entry_path": entry })
        );

        fs::write(
            &config.values,
            "[meta]\nwork_dir = \"/saved\"\n[settings]\nname = \"guest\"\n",
        )
        .unwrap();
        let completed = config.load().unwrap();
        assert_eq!(
            completed["meta"],
            json!({ "work_dir": "/saved", "entry_path": entry })
        );
        assert_eq!(completed["settings"], json!({ "name": "guest" }));

        let saved = format!(
            "# Keep this comment\n{}",
            fs::read_to_string(&config.values).unwrap()
        );
        fs::write(&config.values, &saved).unwrap();
        let other_launch = Config::new(&entry, None).unwrap();
        assert_eq!(other_launch.load().unwrap(), completed);
        assert_eq!(fs::read_to_string(&config.values).unwrap(), saved);
    }

    #[test]
    fn editor_uses_schema_metadata_and_evaluates_visible_values() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("project.ncl");
        fs::write(
            &entry,
            r#"
            let Schema = {
              meta,
              settings.hosts | Array String | doc "Additional hosts." | default = ["localhost"],
              settings.files | { _ : String } | default = {},
              internal | not_exported,
              generated | Number,
            } in
            {
              evaluate = fun definitions => {
                config | Schema = {
                  internal = std.fail_with "hidden configuration was evaluated",
                  generated | force = std.fail_with "derived output was evaluated",
                } & definitions,
                outputs = [],
              },
            }
        "#,
        )
        .unwrap();
        let config = Config::new(&entry, None).unwrap();
        fs::write(&config.values, "[settings]\nhosts = [\"example.org\"]\n").unwrap();
        let options = config.evaluate(&config.load().unwrap()).unwrap();

        assert_eq!(options.keys().collect::<Vec<_>>(), ["meta", "settings"]);
        let Node::Section(settings) = options["settings"].as_ref() else {
            panic!("settings should be a section");
        };
        let Node::Option(hosts) = settings["hosts"].as_ref() else {
            panic!("hosts should be an array input");
        };
        assert_eq!(hosts.description, "Additional hosts.");
        assert_eq!(hosts.value, json!(["example.org"]));
        let Node::Option(files) = settings["files"].as_ref() else {
            panic!("files should be a dictionary input");
        };
        assert_eq!(files.value, json!({}));
    }

    #[test]
    fn optional_record_round_trips_sparse_profile() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("machine.ncl");
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/machine.ncl");
        fs::write(&entry, format!("import {}", nickel_path(&example).unwrap())).unwrap();

        let configuration = Config::new(&entry, Some(directory.path())).unwrap();
        let mut definitions = configuration.load().unwrap();
        let options = configuration.evaluate(&definitions).unwrap();
        assert!(matches!(
            options["openssh"].as_ref(),
            Node::OptionalRecord { children: None, .. }
        ));

        definitions["openssh"] = json!({ "ports": [2222] });
        let options = configuration.evaluate(&definitions).unwrap();
        let Node::OptionalRecord {
            children: Some(fields),
            ..
        } = options["openssh"].as_ref()
        else {
            panic!("enabled OpenSSH should expose its fields");
        };
        let Node::Option(open_firewall) = fields["open_firewall"].as_ref() else {
            panic!("OpenSSH firewall setting should be editable");
        };
        assert_eq!(open_firewall.value, json!(true));

        configuration.save_and_generate(&definitions, true).unwrap();
        assert_eq!(configuration.load().unwrap(), definitions);
        let machine = directory.path().join("machine.json");
        let sshd_config = directory.path().join("etc/ssh/sshd_config");
        let generated = fs::read_to_string(&machine).unwrap();
        assert_eq!(
            parse_json(&generated).unwrap()["openssh"],
            json!({ "open_firewall": true, "ports": [2222] }),
        );
        assert!(
            fs::read_to_string(&sshd_config)
                .unwrap()
                .starts_with("Port 2222\n")
        );

        definitions["openssh"] = json!(false);
        let options = configuration.evaluate(&definitions).unwrap();
        assert!(matches!(
            options["openssh"].as_ref(),
            Node::OptionalRecord { children: None, .. }
        ));
        let written = configuration.save_and_generate(&definitions, true).unwrap();
        assert!(!written.contains(&sshd_config));
        assert_eq!(configuration.load().unwrap(), definitions);
        let generated = fs::read_to_string(&machine).unwrap();
        assert_eq!(parse_json(&generated).unwrap()["openssh"], Value::Null);
    }
}
