use crate::config::Config;
use cursive::Cursive;
use cursive::event::Key;
use cursive::theme::{BorderStyle, Color, ColorStyle, PaletteColor};
use cursive::traits::*;
use cursive::views::{
    Button, Checkbox, Dialog, EditView, LinearLayout, Panel, SelectView, TextView,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Deserialize)]
struct Evaluation {
    config: Value,
    options: BTreeMap<String, Node>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Node {
    Option(OptionSpec),
    Section(BTreeMap<String, Node>),
}

#[derive(Clone, Deserialize)]
struct OptionSpec {
    description: String,
    #[serde(rename = "type")]
    value_type: OptionType,
}

#[derive(Clone, Deserialize)]
struct OptionType {
    kind: Kind,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Bool,
    Nat,
    String,
    List,
    Attrs,
}

#[derive(Clone)]
struct Row {
    path: Vec<String>,
    option: Option<OptionSpec>,
}

struct Session {
    config: Config,
    saved: Value,
    definitions: Value,
    evaluation: Evaluation,
}

fn evaluate(config: &Config, definitions: &Value) -> Result<Evaluation, String> {
    serde_json::from_str(&config.evaluate(definitions)?).map_err(|error| error.to_string())
}

fn lookup<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, key| value.get(key))
}

fn set(value: &mut Value, path: &[String], definition: Value) {
    let (last, parents) = path.split_last().expect("option path is nonempty");
    let parent = parents.iter().fold(value, |node, key| &mut node[key]);
    parent[last] = definition;
}

fn remove(value: &mut Value, path: &[String]) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    if let Some(fields) = value.as_object_mut() {
        if rest.is_empty() {
            fields.remove(key);
        } else if let Some(child) = fields.get_mut(key) {
            remove(child, rest);
            if child.as_object().is_some_and(|fields| fields.is_empty()) {
                fields.remove(key);
            }
        }
    }
}

fn append_rows(list: &mut SelectView<Row>, options: &BTreeMap<String, Node>, path: &[String]) {
    for (name, node) in options {
        let mut child = path.to_vec();
        child.push(name.clone());
        let indent = "  ".repeat(path.len());
        match node {
            Node::Option(spec) => list.add_item(
                format!("{indent}{name}"),
                Row {
                    path: child,
                    option: Some(spec.clone()),
                },
            ),
            Node::Section(children) => {
                list.add_item(
                    format!("{indent}{name}  /"),
                    Row {
                        path: child.clone(),
                        option: None,
                    },
                );
                append_rows(list, children, &child);
            }
        }
    }
}

fn selected(siv: &mut Cursive) -> Option<Arc<Row>> {
    siv.call_on_name("options", |view: &mut SelectView<Row>| view.selection())
        .flatten()
}

fn input_value<'a>(state: &'a Session, path: &[String]) -> &'a Value {
    lookup(&state.definitions, path)
        .or_else(|| lookup(&state.evaluation.config, path))
        .unwrap_or(&Value::Null)
}

fn edit_text(value: &Value, kind: Kind) -> String {
    if kind == Kind::String {
        value.as_str().unwrap_or_default().to_owned()
    } else {
        value.to_string()
    }
}

fn describe(siv: &mut Cursive, row: Option<&Row>) {
    let mut details = LinearLayout::vertical();
    if let Some(row) = row {
        details.add_child(TextView::new(row.path.join(".")).style(cursive::theme::Effect::Bold));
        if let Some(spec) = &row.option {
            let state = siv.user_data::<Session>().unwrap();
            let value = input_value(state, &row.path);
            let effective = lookup(&state.evaluation.config, &row.path).unwrap_or(&Value::Null);
            let origin = if lookup(&state.definitions, &row.path).is_some() {
                "User value"
            } else {
                "From modules"
            };
            details.add_child(TextView::new(&spec.description));
            details.add_child(TextView::new(format!("\nEffective: {effective}\n{origin}")));
            let kind = spec.value_type.kind;
            if kind == Kind::Bool {
                let checkbox = Checkbox::new().with_checked(value.as_bool().unwrap_or(false));
                details.add_child(
                    checkbox
                        .on_change(|s, _| {
                            apply(s);
                        })
                        .with_name("value"),
                );
            } else {
                if matches!(kind, Kind::List | Kind::Attrs) {
                    details.add_child(TextView::new("Enter JSON."));
                }
                details.add_child(
                    EditView::new()
                        .content(edit_text(value, kind))
                        .on_submit(|s, _| {
                            apply(s);
                        })
                        .with_name("value")
                        .full_width(),
                );
            }
            let mut actions = LinearLayout::horizontal();
            if kind != Kind::Bool {
                actions.add_child(Button::new("Apply", |s| {
                    apply(s);
                }));
            }
            actions.add_child(Button::new("Reset", reset));
            details.add_child(actions);
            details.add_child(
                TextView::new("")
                    .style(ColorStyle::front(PaletteColor::TitleSecondary))
                    .with_name("error"),
            );
        } else {
            details.add_child(TextView::new("Select an option in this section."));
        }
    } else {
        details.add_child(TextView::new("No editable options."));
    }
    siv.call_on_name("details", |view: &mut LinearLayout| *view = details);
}

fn footer(siv: &mut Cursive) {
    let state = siv.user_data::<Session>().unwrap();
    let status = if state.definitions == state.saved {
        "Saved"
    } else {
        "Modified"
    };
    let text = format!(
        "{status}   Enter  Edit/Apply   Esc  Options   F2  Save & exit   F5  Preview   F10  Quit"
    );
    siv.call_on_name("footer", |view: &mut TextView| view.set_content(text));
}

fn refresh(siv: &mut Cursive, selected_path: &[String]) {
    let state = siv.user_data::<Session>().unwrap();
    let mut updated = SelectView::new();
    append_rows(&mut updated, &state.evaluation.options, &[]);
    siv.call_on_name("options", |view: &mut SelectView<Row>| {
        view.clear();
        for (label, row) in updated.iter() {
            view.add_item(label, row.clone());
        }
        let index = view.iter().position(|(_, row)| row.path == selected_path);
        if let Some(index) = index {
            let _ = view.set_selection(index);
        }
    });
    let row = selected(siv);
    describe(siv, row.as_deref());
    footer(siv);
}

fn change(siv: &mut Cursive, path: &[String], value: Option<Value>) -> bool {
    let state = siv.user_data::<Session>().unwrap();
    let mut candidate = state.definitions.clone();
    if let Some(value) = value {
        set(&mut candidate, path, value);
    } else {
        remove(&mut candidate, path);
    }
    if candidate != state.definitions {
        match evaluate(&state.config, &candidate) {
            Ok(evaluation) => {
                state.definitions = candidate;
                state.evaluation = evaluation;
            }
            Err(error) => {
                show_error(siv, error);
                return false;
            }
        }
    }
    refresh(siv, path);
    let _ = siv.focus_name("value");
    true
}

fn show_error(siv: &mut Cursive, error: String) {
    siv.call_on_name("error", |view: &mut TextView| view.set_content(error));
    let _ = siv.focus_name("value");
}

fn draft(siv: &mut Cursive) -> Option<(Vec<String>, Result<Value, serde_json::Error>)> {
    let row = selected(siv)?;
    let kind = row.option.as_ref()?.value_type.kind;
    let state = siv.user_data::<Session>().unwrap();
    let current = input_value(state, &row.path);
    if kind == Kind::Bool {
        let before = current.as_bool().unwrap_or(false);
        let after = siv.call_on_name("value", |view: &mut Checkbox| view.is_checked())?;
        (before != after).then(|| (row.path.clone(), Ok(Value::Bool(after))))
    } else {
        let before = edit_text(current, kind);
        let after = siv.call_on_name("value", |view: &mut EditView| view.get_content())?;
        (before != *after).then(|| {
            let value = if kind == Kind::String {
                Ok(Value::String(after.to_string()))
            } else {
                serde_json::from_str(&after)
            };
            (row.path.clone(), value)
        })
    }
}

fn apply(siv: &mut Cursive) -> bool {
    match draft(siv) {
        Some((path, Ok(value))) => change(siv, &path, Some(value)),
        Some((_, Err(error))) => {
            show_error(siv, format!("Invalid JSON: {error}"));
            false
        }
        None => true,
    }
}

fn reset(siv: &mut Cursive) {
    if let Some(row) = selected(siv).filter(|row| row.option.is_some()) {
        change(siv, &row.path, None);
    }
}

fn save(siv: &mut Cursive) {
    if apply(siv) {
        let state = siv.user_data::<Session>().unwrap();
        match state.config.save(&state.definitions) {
            Ok(()) => siv.quit(),
            Err(error) => siv.add_layer(Dialog::info(format!("Could not save: {error}"))),
        }
    }
}

fn preview(siv: &mut Cursive) {
    let state = siv.user_data::<Session>().unwrap();
    let content = serde_json::to_string_pretty(&state.evaluation.config).unwrap();
    siv.add_fullscreen_layer(
        Dialog::around(TextView::new(content).scrollable())
            .title("Resolved configuration")
            .button("Back", |s| {
                s.pop_layer();
            }),
    );
}

fn quit(siv: &mut Cursive) {
    let state = siv.user_data::<Session>().unwrap();
    if state.definitions != state.saved || draft(siv).is_some() {
        siv.add_layer(
            Dialog::text("Discard unsaved changes?")
                .button("Keep editing", |s| {
                    s.pop_layer();
                })
                .button("Discard", Cursive::quit),
        );
    } else {
        siv.quit();
    }
}

pub fn run(config: Config, title: &str) -> Result<(), String> {
    let definitions = config.load()?;
    let evaluation = evaluate(&config, &definitions)?;
    let mut siv = cursive::default();
    siv.set_user_data(Session {
        config,
        saved: definitions.clone(),
        definitions,
        evaluation,
    });
    let mut theme = siv.current_theme().clone();
    theme.shadow = false;
    theme.borders = BorderStyle::Simple;
    theme.palette[PaletteColor::Background] = Color::Rgb(18, 24, 32);
    theme.palette[PaletteColor::View] = Color::Rgb(24, 33, 43);
    theme.palette[PaletteColor::Primary] = Color::Rgb(219, 228, 237);
    theme.palette[PaletteColor::Secondary] = Color::Rgb(159, 178, 193);
    theme.palette[PaletteColor::TitlePrimary] = Color::Rgb(133, 205, 213);
    theme.palette[PaletteColor::TitleSecondary] = Color::Rgb(255, 156, 149);
    theme.palette[PaletteColor::Highlight] = Color::Rgb(53, 100, 112);
    theme.palette[PaletteColor::HighlightInactive] = Color::Rgb(45, 61, 73);
    siv.set_theme(theme);

    let options = SelectView::<Row>::new()
        .on_select(|s, row| {
            describe(s, Some(row));
        })
        .on_submit(|s, _: &Row| {
            let _ = s.focus_name("value");
        })
        .with_name("options")
        .scrollable();
    let details = LinearLayout::vertical().with_name("details").scrollable();
    let panels = LinearLayout::horizontal()
        .child(Panel::new(options).title("Options").fixed_width(30))
        .child(Panel::new(details).title("Selected option").full_width());
    siv.add_fullscreen_layer(
        LinearLayout::vertical()
            .child(TextView::new(title).style(cursive::theme::Effect::Bold))
            .child(panels.full_screen())
            .child(TextView::new("").with_name("footer")),
    );
    siv.add_global_callback(Key::F2, save);
    siv.add_global_callback(Key::F5, preview);
    siv.add_global_callback(Key::F10, quit);
    siv.add_global_callback(Key::Esc, |s| {
        if s.screen().len() > 1 {
            s.pop_layer();
        } else {
            let _ = s.focus_name("options");
        }
    });
    refresh(&mut siv, &[]);
    let _ = siv.focus_name("options");
    siv.try_run().map_err(|error| error.to_string())
}
