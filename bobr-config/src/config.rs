use nickel_lang_core::error::Error;
use nickel_lang_core::error::report::{ColorOpt, report_as_str};
use nickel_lang_core::eval::value::{NickelValue, ValueContentRef, ValueContentRefMut};
use nickel_lang_core::eval::{Closure, cache::CacheImpl};
use nickel_lang_core::identifier::LocIdent;
use nickel_lang_core::label::ty_path::Elem;
use nickel_lang_core::parser::lexer::{Lexer, NormalToken, Token};
use nickel_lang_core::pretty::ident_quoted;
use nickel_lang_core::program::{Program, ProgramBuilder};
use nickel_lang_core::serialize::{self, ExportFormat};
use nickel_lang_core::term::record::RecordData;
use nickel_lang_core::term::{MergePriority, RuntimeContract, UnaryOp, make};
use nickel_lang_core::typ::{Type, TypeF};
use serde::Deserialize;
use std::collections::BTreeMap;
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
    Array(ArraySpec),
    Section(Options),
}

pub(crate) struct ArraySpec {
    pub(crate) description: String,
    pub(crate) children: Vec<Arc<Node>>,
    pub(crate) value: String,
    pub(crate) element_default: String,
}

pub(crate) struct OptionSpec {
    pub(crate) description: String,
    pub(crate) value: EditValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditValue {
    Bool(bool),
    String(String),
    Number(String),
}

impl EditValue {
    pub(crate) fn from_nickel(value: &NickelValue) -> Option<Self> {
        if let Some(value) = value.as_bool() {
            Some(Self::Bool(value))
        } else if let Some(value) = value.as_string() {
            Some(Self::String(value.as_str().to_owned()))
        } else {
            value.as_number().map(|_| Self::Number(value.to_string()))
        }
    }

    pub(crate) fn into_nickel(self) -> Result<NickelValue, String> {
        match self {
            Self::Bool(value) => Ok(NickelValue::bool_value_posless(value)),
            Self::String(value) => Ok(NickelValue::string_posless(value)),
            Self::Number(source) => {
                let source = source.trim();
                let magnitude = source.strip_prefix('-').unwrap_or(source);
                let mut lexer = Lexer::new(magnitude);
                let Some(Ok((
                    0,
                    Token::Normal(
                        NormalToken::DecNumLiteral(number)
                        | NormalToken::HexNumLiteral(number)
                        | NormalToken::OctNumLiteral(number)
                        | NormalToken::BinNumLiteral(number),
                    ),
                    end,
                ))) = lexer.next()
                else {
                    return Err("Enter a number.".to_owned());
                };
                if end != magnitude.len() {
                    return Err("Enter a number.".to_owned());
                }
                let number = if magnitude == source { number } else { -number };
                Ok(NickelValue::number_posless(number))
            }
        }
    }
}

pub(crate) fn read_editor_data(source: String) -> Result<NickelValue, String> {
    read_data(build_program(
        ProgramBuilder::new().add_source_string(source, "<editor data>"),
    )?)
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
            values: entry.with_extension("values.ncl"),
            entry,
            work_dir,
        })
    }

    fn invocation(&self, profile: &str, expression: &str) -> Result<Program<CacheImpl>, String> {
        let source = format!(
            "let runtime = ({RUNTIME}) in
             let result = (import {entry}).evaluate ({profile})
             in {expression}",
            entry = nickel_path(&self.entry)?,
        );
        build_program(ProgramBuilder::new().add_source_string(source, "<source>"))
    }

    pub(crate) fn load(&self) -> Result<NickelValue, String> {
        let mut definitions = match fs::metadata(&self.values) {
            Ok(_) => read_data(build_program(ProgramBuilder::new().add_path(&self.values))?)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => NickelValue::empty_record(),
            Err(error) => return Err(format!("{}: {error}", self.values.display())),
        };
        if definitions.as_record().is_none() {
            return Err("Expected a profile record".to_owned());
        }
        let mut meta = record_field(&definitions, "meta")
            .cloned()
            .unwrap_or_else(NickelValue::empty_record);
        if meta.as_record().is_none() {
            return Err("Expected a record for profile meta".to_owned());
        }
        let mut changed = false;
        for (name, path) in [("work_dir", &self.work_dir), ("entry_path", &self.entry)] {
            if record_field(&meta, name).is_none() {
                set_record_field(
                    &mut meta,
                    name,
                    Some(NickelValue::string_posless(path_string(path)?)),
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
            set_record_field(&mut definitions, "meta", Some(meta));
            let (path, temporary) = stage(profile_output(profile, &definitions.to_string()))?;
            temporary
                .persist(&path)
                .map_err(|error| format!("{}: {}", path.display(), error.error))?;
        }
        Ok(definitions)
    }

    pub(crate) fn evaluate(&self, profile: &str) -> Result<Options, String> {
        let mut program = self.invocation(profile, "result.config")?;
        let config = program
            .eval()
            .map_err(|error| nickel_error(&program, error))?;
        read_options(&mut program, &config, "")
    }

    pub(crate) fn save_and_generate(
        &self,
        profile_source: &str,
        profile_changed: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let outputs: Vec<Output> = serde_json::from_str(&export(
            self.invocation(profile_source, "runtime.plan result")?,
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
            files.push(profile_output(profile, profile_source));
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

    pub(crate) fn generate_saved(&self) -> Result<Vec<PathBuf>, String> {
        self.load()?;
        self.save_and_generate(&format!("import {}", nickel_path(&self.values)?), false)
    }
}

fn read_options(
    program: &mut Program<CacheImpl>,
    config: &NickelValue,
    prefix: &str,
) -> Result<Options, String> {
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
        let name_text = ident_quoted(name);
        let path = if prefix.is_empty() {
            name_text
        } else {
            format!("{prefix}.{name_text}")
        };
        let Some(value) = field.value_with_pending_contracts() else {
            if metadata.opt() {
                continue;
            }
            return Err(format!("Missing value for option `{path}`"));
        };
        let value = eval_value(program, value)?;
        let node = read_node(
            program,
            &value,
            &field.pending_contracts,
            &path,
            metadata.doc().unwrap_or_default(),
        )?;
        if matches!(&node, Node::Section(children) if children.is_empty()) {
            continue;
        }
        options.insert(name.label().to_owned(), Arc::new(node));
    }

    Ok(options)
}

fn read_node(
    program: &mut Program<CacheImpl>,
    value: &NickelValue,
    contracts: &[RuntimeContract],
    path: &str,
    description: &str,
) -> Result<Node, String> {
    if let Some(variant) = value.as_enum_variant()
        && matches!(variant.tag.label(), "None" | "Some")
        && is_optional_record(program, contracts)?
    {
        let children = variant
            .arg
            .as_ref()
            .map(|arg| {
                let record = eval_value(program, arg.clone())?;
                read_options(program, &record, path)
            })
            .transpose()?;
        Ok(Node::OptionalRecord {
            description: description.to_owned(),
            children,
        })
    } else if let Some(array) = value.as_array() {
        let array = array.into_opt();
        let item_contracts = array.map_or(&[][..], |array| array.pending_contracts.as_slice());
        let element_default = array_element_default(program, item_contracts, path)?;
        let item_path = format!("{path}[]");
        let mut children = Vec::new();
        if let Some(array) = array {
            for item in array.iter_with_pending_contracts(value.pos_idx()) {
                let item = eval_value(program, item)?;
                let node = read_node(program, &item, item_contracts, &item_path, "")?;
                children.push(Arc::new(node));
            }
        }
        Ok(Node::Array(ArraySpec {
            description: description.to_owned(),
            children,
            value: force_data(program, value.clone())?.to_string(),
            element_default: element_default.to_string(),
        }))
    } else if value.as_record().is_some() {
        for contract in contracts {
            if matches!(
                editable_type(program, contract)?.map(|ty| ty.typ),
                Some(TypeF::Dict { .. })
            ) {
                return Err(format!("Editable dictionary at `{path}`"));
            }
        }
        Ok(Node::Section(read_options(program, value, path)?))
    } else {
        let value = EditValue::from_nickel(value)
            .ok_or_else(|| format!("Unsupported editable value at `{path}`"))?;
        Ok(Node::Option(OptionSpec {
            description: description.to_owned(),
            value,
        }))
    }
}

fn array_element_default(
    program: &mut Program<CacheImpl>,
    contracts: &[RuntimeContract],
    path: &str,
) -> Result<NickelValue, String> {
    let mut inferred = None;
    for contract in contracts {
        if let Some(ty) = editable_type(program, contract)? {
            let value = match &ty.typ {
                TypeF::Bool => Some(NickelValue::bool_false()),
                TypeF::Number => Some(NickelValue::number_posless(0)),
                TypeF::String => Some(NickelValue::string_posless("")),
                TypeF::Record(_) => Some(NickelValue::empty_record()),
                TypeF::Array(_) => Some(NickelValue::array_posless(Default::default(), Vec::new())),
                TypeF::Dict { .. } => return Err(format!("Editable dictionary at `{path}[]`")),
                TypeF::Enum(_) if option_payload_type(&ty).is_some() => {
                    Some(NickelValue::enum_tag_posless("None"))
                }
                _ => None,
            };
            inferred = inferred.or(value);
        } else if eval_value(program, contract.contract.clone())?
            .as_record()
            .is_some()
        {
            inferred = inferred.or(Some(NickelValue::empty_record()));
        }
    }
    let value = inferred.ok_or_else(|| format!("Missing array element default for `{path}`"))?;
    let checked =
        RuntimeContract::apply_all(value.clone(), contracts.iter().cloned(), value.pos_idx());
    force_data(program, checked)
        .map_err(|error| format!("Invalid array element default for `{path}`\n{error}"))?;
    Ok(value)
}

fn label_type(contract: &RuntimeContract) -> Option<Type> {
    let mut ty = (*contract.label.typ).clone();
    for part in contract.label.path.iter() {
        ty = match (part, ty.typ) {
            (Elem::Array, TypeF::Array(item)) => *item,
            (Elem::Field(name), TypeF::Record(rows)) => *rows.find_row(name.into())?.0.typ,
            (Elem::Dict, TypeF::Dict { type_fields, .. }) => *type_fields,
            _ => return None,
        };
    }
    Some(ty)
}

fn editable_type(
    program: &mut Program<CacheImpl>,
    contract: &RuntimeContract,
) -> Result<Option<Type>, String> {
    match label_type(contract) {
        Some(ty) if !matches!(ty.typ, TypeF::Contract(_)) => Ok(Some(ty)),
        _ => Ok(eval_value(program, contract.contract.clone())?
            .as_type()
            .map(|data| data.typ.clone())),
    }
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
        let payload = editable_type(program, contract)?
            .as_ref()
            .and_then(option_payload_type);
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

fn eval_value(program: &mut Program<CacheImpl>, value: NickelValue) -> Result<NickelValue, String> {
    program
        .eval_closure(value.into())
        .map_err(|error| nickel_error(program, error.into()))
}

fn force_data(program: &mut Program<CacheImpl>, value: NickelValue) -> Result<NickelValue, String> {
    let expression = make::op1(
        UnaryOp::Force {
            ignore_not_exported: true,
        },
        value,
    );
    plain_data(&eval_value(program, expression)?)
}

fn read_data(mut program: Program<CacheImpl>) -> Result<NickelValue, String> {
    let value = program
        .eval_full_for_export()
        .map_err(|error| nickel_error(&program, error))?;
    plain_data(&value)
}

// Keep evaluated data, dropping field annotations and references to the evaluator.
fn plain_data(value: &NickelValue) -> Result<NickelValue, String> {
    match value.content_ref() {
        ValueContentRef::Record(record) => {
            let mut fields = RecordData::default();
            if let Some(record) = record.into_opt() {
                for (name, field) in &record.fields {
                    if let Some(value) = &field.value {
                        fields.fields.insert(*name, plain_data(value)?.into());
                    }
                }
            }
            Ok(NickelValue::record_posless(fields))
        }
        ValueContentRef::Array(array) => {
            let items = array
                .into_opt()
                .into_iter()
                .flat_map(|array| array.array.iter())
                .map(plain_data)
                .collect::<Result<_, _>>()?;
            Ok(NickelValue::array_posless(items, Vec::new()))
        }
        ValueContentRef::EnumVariant(variant) => {
            let arg = variant.arg.as_ref().map(plain_data).transpose()?;
            Ok(NickelValue::enum_variant_posless(variant.tag, arg))
        }
        ValueContentRef::Thunk(thunk) => plain_data(&thunk.get_owned().value),
        ValueContentRef::Null
        | ValueContentRef::Bool(_)
        | ValueContentRef::Number(_)
        | ValueContentRef::String(_) => Ok(value.clone()),
        _ => Err("Expected a Nickel data value".to_owned()),
    }
}

pub(crate) fn record_field<'a>(value: &'a NickelValue, name: &str) -> Option<&'a NickelValue> {
    let name = LocIdent::from(name);
    value
        .as_record()?
        .into_opt()?
        .fields
        .get(&name)?
        .value
        .as_ref()
}

pub(crate) fn set_record_field(record: &mut NickelValue, name: &str, value: Option<NickelValue>) {
    let ValueContentRefMut::Record(fields) = record.content_make_mut() else {
        unreachable!("profile updates always target a record");
    };
    let name = LocIdent::from(name);
    if let Some(fields) = fields.into_opt() {
        if let Some(value) = value {
            fields.fields.insert(name, value.into());
        } else {
            fields.fields.shift_remove(&name);
            if fields.fields.is_empty() {
                *record = NickelValue::empty_record();
            }
        }
    } else if let Some(value) = value {
        let mut fields = RecordData::default();
        fields.fields.insert(name, value.into());
        *record = NickelValue::record_posless(fields);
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

fn profile_output(path: PathBuf, profile: &str) -> Output {
    Output {
        path,
        content: format!("{profile}\n"),
        executable: false,
    }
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

fn nickel_path(path: &Path) -> Result<String, String> {
    Ok(NickelValue::string_posless(path_string(path)?).to_string())
}

fn path_string(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))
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
    use serde_json::{Value, json};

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

        config.generate_saved().unwrap();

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
        let meta = record_field(&initial, "meta").unwrap();
        assert_eq!(
            record_field(meta, "work_dir")
                .unwrap()
                .as_string()
                .unwrap()
                .as_str(),
            path_string(&work_dir).unwrap()
        );
        assert_eq!(
            record_field(meta, "entry_path")
                .unwrap()
                .as_string()
                .unwrap()
                .as_str(),
            path_string(&entry).unwrap()
        );

        fs::write(
            &config.values,
            r#"{ meta.work_dir = "/saved", settings.name = "guest", settings.option = 'Some "None" }"#,
        )
        .unwrap();
        let completed = config.load().unwrap();
        let meta = record_field(&completed, "meta").unwrap();
        assert_eq!(
            record_field(meta, "work_dir")
                .unwrap()
                .as_string()
                .unwrap()
                .as_str(),
            "/saved"
        );
        assert_eq!(
            record_field(meta, "entry_path")
                .unwrap()
                .as_string()
                .unwrap()
                .as_str(),
            path_string(&entry).unwrap()
        );
        let settings = record_field(&completed, "settings").unwrap();
        let option = record_field(settings, "option")
            .unwrap()
            .as_enum_variant()
            .unwrap();
        assert_eq!(option.tag.label(), "Some");
        assert_eq!(
            option.arg.as_ref().unwrap().as_string().unwrap().as_str(),
            "None"
        );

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
            let Peer = {
              host | String | default = "localhost",
              ports | Array Number | default = [],
            } in
            let Option = fun T => [| 'None, 'Some T |] in
            let Schema = {
              meta,
              settings.hosts | Array String | doc "Additional hosts." | default = ["localhost"],
              settings.peers | Array Peer | default = [],
              settings.matrix | Array (Array Number) | default = [[]],
              settings.optional_peers | Array (Option Peer) | default = ['None],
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
        fs::write(
            &config.values,
            r#"{
          settings.hosts = ["example.org"],
          settings.peers = [{ ports = [22] }],
        }"#,
        )
        .unwrap();
        let options = config
            .evaluate(&config.load().unwrap().to_string())
            .unwrap();

        assert_eq!(options.keys().collect::<Vec<_>>(), ["meta", "settings"]);
        let Node::Section(settings) = options["settings"].as_ref() else {
            panic!("settings should be a section");
        };
        let Node::Array(hosts) = settings["hosts"].as_ref() else {
            panic!("hosts should be an array");
        };
        assert_eq!(hosts.description, "Additional hosts.");
        assert!(matches!(
            hosts.children[0].as_ref(),
            Node::Option(OptionSpec { value: EditValue::String(value), .. }) if value == "example.org"
        ));
        let Node::Array(peers) = settings["peers"].as_ref() else {
            panic!("peers should be an array");
        };
        assert_eq!(peers.element_default, "{}");
        let Node::Section(peer) = peers.children[0].as_ref() else {
            panic!("peer should be a record");
        };
        assert!(matches!(
            peer["host"].as_ref(),
            Node::Option(OptionSpec { value: EditValue::String(value), .. }) if value == "localhost"
        ));
        assert!(matches!(
            peer["ports"].as_ref(),
            Node::Array(ports) if ports.element_default == "0" && ports.children.len() == 1
        ));
        let Node::Array(matrix) = settings["matrix"].as_ref() else {
            panic!("matrix should be an array");
        };
        assert_eq!(
            read_editor_data(matrix.element_default.clone()).unwrap(),
            NickelValue::array_posless(Default::default(), Vec::new()),
        );
        assert!(matches!(
            matrix.children[0].as_ref(),
            Node::Array(row) if row.element_default == "0" && row.children.is_empty()
        ));
        let Node::Array(peers) = settings["optional_peers"].as_ref() else {
            panic!("optional peers should be an array");
        };
        assert_eq!(peers.element_default, "'None");
        assert!(matches!(
            peers.children[0].as_ref(),
            Node::OptionalRecord { children: None, .. }
        ));
    }

    #[test]
    fn editor_rejects_dictionaries_and_invalid_element_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("project.ncl");
        let config = Config::new(&entry, None).unwrap();
        fs::write(
            &entry,
            r#"{
              evaluate = fun _ => {
                config.settings.files | { _ : Dyn } = {},
                outputs = [],
              },
            }"#,
        )
        .unwrap();
        assert_eq!(
            config.evaluate("{}").err().unwrap(),
            "Editable dictionary at `settings.files`",
        );
        fs::write(
            &entry,
            r#"
            let Positive = std.contract.from_predicate (fun value => value > 0) in
            {
              evaluate = fun _ => {
                config.ports | Array { port | Positive | default = 0 } = [],
                outputs = [],
              },
            }"#,
        )
        .unwrap();
        assert!(
            config
                .evaluate("{}")
                .err()
                .unwrap()
                .contains("Invalid array element default for `ports`"),
        );
    }

    #[test]
    fn number_inputs_accept_only_number_literals() {
        let number = |input: &str| EditValue::Number(input.into()).into_nickel();
        assert_eq!(number(" -42 ").unwrap(), NickelValue::number_posless(-42));
        assert_eq!(number("0x10").unwrap(), NickelValue::number_posless(16));
        for input in [
            "1 + 2",
            "1/2",
            "1 # comment",
            "import \"number.ncl\"",
            "true",
            "[1]",
        ] {
            assert!(number(input).is_err(), "{input}");
        }
    }

    #[test]
    fn optional_record_round_trips_sparse_profile() {
        let directory = tempfile::tempdir().unwrap();
        let entry = directory.path().join("machine.ncl");
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/machine.ncl");
        fs::write(&entry, format!("import {}", nickel_path(&example).unwrap())).unwrap();

        let configuration = Config::new(&entry, Some(directory.path())).unwrap();
        let mut definitions = configuration.load().unwrap();
        let options = configuration.evaluate(&definitions.to_string()).unwrap();
        assert!(matches!(
            options["openssh"].as_ref(),
            Node::OptionalRecord { children: None, .. }
        ));

        let openssh = read_editor_data("'Some { ports = [{ port = 2222 }, {}] }".into()).unwrap();
        set_record_field(&mut definitions, "openssh", Some(openssh));
        let options = configuration.evaluate(&definitions.to_string()).unwrap();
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
        assert_eq!(open_firewall.value, EditValue::Bool(true));
        assert!(
            matches!(fields["ports"].as_ref(), Node::Array(ports) if ports.element_default == "{}")
        );

        configuration
            .save_and_generate(&definitions.to_string(), true)
            .unwrap();
        assert_eq!(configuration.load().unwrap(), definitions);
        let machine = directory.path().join("machine.json");
        let sshd_config = directory.path().join("etc/ssh/sshd_config");
        let generated = fs::read_to_string(&machine).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&generated).unwrap()["openssh"],
            json!({ "open_firewall": true, "ports": [{"port": 2222}, {"port": 22}] }),
        );
        assert!(
            fs::read_to_string(&sshd_config)
                .unwrap()
                .starts_with("Port 2222\nPort 22\n")
        );

        set_record_field(
            &mut definitions,
            "openssh",
            Some(NickelValue::enum_tag_posless("None")),
        );
        let options = configuration.evaluate(&definitions.to_string()).unwrap();
        assert!(matches!(
            options["openssh"].as_ref(),
            Node::OptionalRecord { children: None, .. }
        ));
        let written = configuration
            .save_and_generate(&definitions.to_string(), true)
            .unwrap();
        assert!(!written.contains(&sshd_config));
        assert_eq!(configuration.load().unwrap(), definitions);
        let generated = fs::read_to_string(&machine).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&generated).unwrap()["openssh"],
            Value::Null
        );
    }
}
