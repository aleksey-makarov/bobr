mod terminal;

use crate::GENERATING;
use crate::config::{Config, EditValue, Node, OptionSpec, Options, record_field, set_record_field};
use cursive::align::HAlign;
use cursive::event::{Event, EventResult, EventTrigger, Key};
use cursive::theme::{BorderStyle, Color, ColorStyle, Effect, PaletteColor};
use cursive::traits::*;
use cursive::utils::{
    lines::simple::{simple_prefix, simple_suffix},
    markup::StyledString,
};
use cursive::view::Margins;
use cursive::views::{
    Button, Canvas, Checkbox, Dialog, DummyView, EditView, LinearLayout, OnEventView, OnLayoutView,
    PaddedView, SelectView, TextView,
};
use cursive::{Cursive, CursiveRunnable, View};
use indicatif::ProgressStyle;
use nickel_lang_core::eval::value::NickelValue;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

#[derive(Clone)]
struct Row {
    path: Vec<PathPart>,
    node: Arc<Node>,
}

#[derive(Clone, PartialEq, Eq)]
enum PathPart {
    Field(String),
    OptionalRecord(String),
}

impl PathPart {
    fn field_name(&self) -> &str {
        match self {
            Self::Field(name) | Self::OptionalRecord(name) => name,
        }
    }
}

struct Session {
    config: Config,
    saved: NickelValue,
    definitions: NickelValue,
    options: Options,
    written: Vec<PathBuf>,
    generation: Arc<Mutex<Option<Generation>>>,
}

struct Generation {
    started: Instant,
    worker: JoinHandle<Result<SaveResult, String>>,
}

struct SaveResult {
    profile: String,
    edit: Option<(Vec<PathPart>, Option<Options>)>,
    outputs: Result<Vec<PathBuf>, String>,
}

fn optional_payload(value: &NickelValue) -> Option<&NickelValue> {
    let variant = value.as_enum_variant()?;
    if variant.tag.label() == "Some" {
        variant.arg.as_ref()
    } else {
        None
    }
}

fn child_record<'a>(record: &'a NickelValue, part: &PathPart) -> Option<&'a NickelValue> {
    let value = record_field(record, part.field_name())?;
    match part {
        PathPart::Field(_) => Some(value),
        PathPart::OptionalRecord(_) => optional_payload(value),
    }
}

fn lookup<'a>(record: &'a NickelValue, path: &[PathPart]) -> Option<&'a NickelValue> {
    let (last, parents) = path.split_last()?;
    let parent = parents.iter().try_fold(record, child_record)?;
    record_field(parent, last.field_name())
}

fn some(value: NickelValue) -> NickelValue {
    NickelValue::enum_variant_posless("Some", Some(value))
}

fn update(record: &mut NickelValue, path: &[PathPart], definition: Option<NickelValue>) {
    let (part, rest) = path.split_first().expect("option path is nonempty");
    let replacement = if rest.is_empty() {
        definition
    } else {
        let existing = child_record(record, part);
        if existing.is_none() && definition.is_none() {
            return;
        }
        let mut child = existing.cloned().unwrap_or_else(NickelValue::empty_record);
        update(&mut child, rest, definition);
        match part {
            PathPart::OptionalRecord(_) => Some(some(child)),
            PathPart::Field(_) if child.as_record().is_some_and(|fields| fields.is_empty()) => None,
            PathPart::Field(_) => Some(child),
        }
    };
    set_record_field(record, part.field_name(), replacement);
}

fn append_rows(rows: &mut Vec<Row>, options: &Options, path: &[PathPart]) {
    for (name, node) in options {
        let mut child = path.to_vec();
        child.push(match node.as_ref() {
            Node::OptionalRecord { .. } => PathPart::OptionalRecord(name.clone()),
            _ => PathPart::Field(name.clone()),
        });
        rows.push(Row {
            path: child.clone(),
            node: Arc::clone(node),
        });
        match node.as_ref() {
            Node::Section(children)
            | Node::OptionalRecord {
                children: Some(children),
                ..
            } => append_rows(rows, children, &child),
            _ => (),
        }
    }
}

fn row_label(row: &Row, width: usize) -> StyledString {
    let (name, parents) = row.path.split_last().expect("option path is nonempty");
    let name = format!("{}{}", "  ".repeat(parents.len()), name.field_name());
    let description = match row.node.as_ref() {
        Node::Section(_) => return StyledString::styled(name, Effect::Bold),
        Node::Option(spec) => &spec.description,
        Node::OptionalRecord { description, .. } => description,
    };

    let mut label = StyledString::plain(name);
    let separator = StyledString::plain(" — ");
    let available = width.saturating_sub(label.width() + separator.width());
    if available > 0 && !description.trim().is_empty() {
        let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
        let description = if simple_prefix(&description, available).length == description.len() {
            description
        } else {
            let prefix = simple_prefix(&description, available - 1);
            format!("{}…", description[..prefix.length].trim_end())
        };
        label.append(separator);
        label.append_styled(description, ColorStyle::front(PaletteColor::Secondary));
    }
    label
}

fn selected(siv: &mut Cursive) -> Option<Arc<Row>> {
    siv.call_on_name("options", |view: &mut SelectView<Row>| view.selection())
        .flatten()
}

fn input_value(state: &Session, path: &[PathPart], option: &OptionSpec) -> EditValue {
    lookup(&state.definitions, path)
        .map(EditValue::from_nickel)
        .unwrap_or_else(|| option.value.clone())
}

fn describe(siv: &mut Cursive, row: Option<&Row>) {
    let mut details = LinearLayout::vertical();
    if let Some(row) = row {
        if matches!(row.node.as_ref(), Node::Section(_)) {
            details.add_child(TextView::new("Select an option in this section."));
        } else {
            let state = siv.user_data::<Session>().unwrap();
            let origin = if lookup(&state.definitions, &row.path).is_some() {
                "User value"
            } else {
                "Default"
            };
            details.add_child(TextView::new(format!("\n{origin}")).no_wrap());
            match row.node.as_ref() {
                Node::OptionalRecord { children, .. } => {
                    let checked = children.is_some();
                    let path = row.path.clone();
                    details.add_child(
                        Checkbox::labelled("Set")
                            .with_checked(checked)
                            .on_change(move |s, enabled| {
                                let value = if enabled {
                                    some(NickelValue::empty_record())
                                } else {
                                    NickelValue::enum_tag_posless("None")
                                };
                                if !change(s, &path, Some(value)) {
                                    s.call_on_name("value", |checkbox: &mut Checkbox| {
                                        let _ = checkbox.set_checked(checked);
                                    });
                                }
                            })
                            .with_name("value"),
                    );
                }
                Node::Option(spec) => {
                    add_value_editor(&mut details, input_value(state, &row.path, spec))
                }
                Node::Section(_) => unreachable!(),
            }
            let launch_path = matches!(row.path.as_slice(), [PathPart::Field(section), PathPart::Field(name)]
                if section == "meta" && matches!(name.as_str(), "work_dir" | "entry_path"));
            if !launch_path {
                details
                    .add_child(LinearLayout::horizontal().child(Button::new_raw("[Reset]", reset)));
            }
            details.add_child(
                TextView::new("")
                    .style(ColorStyle::front(PaletteColor::TitleSecondary))
                    .with_name("error"),
            );
        }
    } else {
        details.add_child(TextView::new("No editable options."));
    }
    siv.call_on_name("details", |view: &mut LinearLayout| *view = details);
}

fn add_value_editor(details: &mut LinearLayout, value: EditValue) {
    if let EditValue::Bool(checked) = value {
        details.add_child(
            Checkbox::new()
                .with_checked(checked)
                .on_change(|s, _| {
                    apply(s);
                })
                .with_name("value"),
        );
        return;
    }

    if matches!(&value, EditValue::Nickel(text) if text.starts_with(['[', '{'])) {
        details.add_child(TextView::new("Enter a Nickel value."));
    }
    let text = match value {
        EditValue::String(text) | EditValue::Nickel(text) => text,
        EditValue::Bool(_) => unreachable!(),
    };
    details.add_child(
        EditView::new()
            .content(text)
            .on_submit(|s, _| {
                apply(s);
            })
            .with_name("value")
            .full_width(),
    );
}

fn update_status(siv: &mut Cursive) {
    let state = siv.user_data::<Session>().unwrap();
    let status = if state.definitions == state.saved {
        "Saved"
    } else {
        "Modified"
    };
    siv.call_on_name("title", |view: &mut Canvas<&'static str>| {
        *view.state_mut() = status;
    });
}

fn refresh(siv: &mut Cursive, selected_path: &[PathPart]) {
    let state = siv.user_data::<Session>().unwrap();
    let mut rows = Vec::new();
    append_rows(&mut rows, &state.options, &[]);
    siv.call_on_name("options", |view: &mut SelectView<Row>| {
        view.clear();
        view.add_all(
            rows.into_iter()
                .map(|row| (row_label(&row, usize::MAX), row)),
        );
        let index = view.iter().position(|(_, row)| row.path == selected_path);
        if let Some(index) = index {
            let _ = view.set_selection(index);
        }
    });
    let row = selected(siv);
    describe(siv, row.as_deref());
    update_status(siv);
}

fn change(siv: &mut Cursive, path: &[PathPart], value: Option<NickelValue>) -> bool {
    let state = siv.user_data::<Session>().unwrap();
    let mut candidate = state.definitions.clone();
    update(&mut candidate, path, value);
    if candidate != state.definitions {
        match state.config.evaluate(&candidate.to_string()) {
            Ok(options) => {
                state.definitions = candidate;
                state.options = options;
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

fn draft(siv: &mut Cursive) -> Option<(Vec<PathPart>, EditValue)> {
    let row = selected(siv)?;
    let Node::Option(option) = row.node.as_ref() else {
        return None;
    };
    let state = siv.user_data::<Session>().unwrap();
    let current = input_value(state, &row.path, option);
    let value = if let EditValue::Bool(before) = current {
        let after = siv.call_on_name("value", |view: &mut Checkbox| view.is_checked())?;
        (before != after).then_some(EditValue::Bool(after))
    } else {
        let after = siv.call_on_name("value", |view: &mut EditView| view.get_content())?;
        match current {
            EditValue::String(before) if before != *after => {
                Some(EditValue::String(after.to_string()))
            }
            EditValue::Nickel(before) if before != *after => {
                Some(EditValue::Nickel(after.to_string()))
            }
            _ => None,
        }
    };
    value.map(|value| (row.path.clone(), value))
}

fn parsed_draft(siv: &mut Cursive) -> Result<Option<(Vec<PathPart>, NickelValue)>, String> {
    draft(siv)
        .map(|(path, value)| value.into_nickel().map(|value| (path, value)))
        .transpose()
}

fn apply(siv: &mut Cursive) -> bool {
    match parsed_draft(siv) {
        Ok(Some((path, value))) => change(siv, &path, Some(value)),
        Err(error) => {
            show_error(siv, error);
            false
        }
        Ok(None) => true,
    }
}

fn reset(siv: &mut Cursive) {
    if let Some(row) = selected(siv).filter(|row| !matches!(row.node.as_ref(), Node::Section(_))) {
        change(siv, &row.path, None);
    }
}

fn save(siv: &mut Cursive) {
    let draft = match parsed_draft(siv) {
        Ok(draft) => draft,
        Err(error) => {
            show_error(siv, error);
            return;
        }
    };
    let state = siv.user_data::<Session>().unwrap();
    let config = state.config.clone();
    let mut definitions = state.definitions.clone();
    let path = draft.map(|(path, value)| {
        update(&mut definitions, &path, Some(value));
        path
    });
    let validate = definitions != state.definitions;
    let profile_changed = definitions != state.saved;
    let profile = definitions.to_string();
    let started = Instant::now();
    let worker = thread::Builder::new()
        .name("generate".into())
        .spawn(move || {
            let options = validate.then(|| config.evaluate(&profile)).transpose()?;
            let outputs = config.save_and_generate(&profile, profile_changed);
            Ok(SaveResult {
                profile,
                edit: path.map(|path| (path, options)),
                outputs,
            })
        });
    match worker {
        Ok(worker) => {
            *state.generation.lock().unwrap() = Some(Generation { started, worker });
            siv.set_fps(10);
        }
        Err(error) => siv.add_layer(Dialog::info(format!("Could not start generation: {error}"))),
    }
}

fn finish_generation(siv: &mut Cursive) {
    let state = siv.user_data::<Session>().unwrap();
    let generation = {
        let mut generation = state.generation.lock().unwrap();
        if !generation
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            return;
        }
        generation.take().unwrap()
    };
    siv.set_fps(0);
    let result = match generation.worker.join() {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => {
            show_error(siv, error);
            return;
        }
        Err(_) => {
            siv.add_layer(Dialog::info(
                "Configuration generation failed unexpectedly.",
            ));
            return;
        }
    };
    let state = siv.user_data::<Session>().unwrap();
    match result.outputs {
        Ok(written) => {
            state.written = written;
            siv.quit();
        }
        Err(error) => {
            if let Some((path, options)) = result.edit {
                if let Some(options) = options {
                    match EditValue::Nickel(result.profile).into_nickel() {
                        Ok(definitions) => state.definitions = definitions,
                        Err(error) => {
                            show_error(siv, error);
                            return;
                        }
                    }
                    state.options = options;
                }
                refresh(siv, &path);
                let _ = siv.focus_name("value");
            }
            siv.add_layer(Dialog::info(format!("Could not generate: {error}")));
        }
    }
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

pub(crate) fn run(config: Config, title: &str) -> Result<Vec<PathBuf>, String> {
    let definitions = config.load()?;
    let options = config.evaluate(&definitions.to_string())?;
    let mut siv = CursiveRunnable::new(terminal::init);
    let generation = Arc::new(Mutex::new(None::<Generation>));
    siv.set_user_data(Session {
        config,
        saved: definitions.clone(),
        definitions,
        options,
        written: Vec::new(),
        generation: Arc::clone(&generation),
    });
    let mut theme = siv.current_theme().clone();
    theme.shadow = false;
    theme.borders = BorderStyle::None;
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
        .with_name("options");
    let options = OnLayoutView::new(options, |view, size| {
        for (label, row) in view.get_mut().iter_mut() {
            *label = row_label(row, size.x);
        }
        view.layout(size);
    })
    .scrollable();
    // Keep unhandled navigation keys from moving focus to the other pane.
    let pane_navigation = |event: &Event| {
        matches!(
            event,
            Event::Key(Key::Up | Key::Down | Key::Tab) | Event::Shift(Key::Tab)
        )
    };
    let options = OnEventView::new(options)
        .on_event(EventTrigger::from_fn(pane_navigation), |_| {})
        .full_screen();
    let separator = Canvas::new(())
        .with_draw(|_, printer| {
            printer.with_color(ColorStyle::front(PaletteColor::Secondary), |printer| {
                printer.print_hline((0, 0), printer.size.x, "─");
            });
        })
        .fixed_height(1);
    let details = LinearLayout::vertical()
        .with_name("details")
        .full_screen()
        .max_height(9);
    let details =
        OnEventView::new(details).on_event(EventTrigger::from_fn(pane_navigation), |_| {});
    let entry = title.to_owned();
    let title_generation = Arc::clone(&generation);
    let spinner = ProgressStyle::default_spinner();
    let title = Canvas::new("Saved")
        .with_draw(move |status, printer| {
            let text = match title_generation.lock().unwrap().as_ref() {
                Some(job) => {
                    let elapsed = job.started.elapsed();
                    let frame = spinner.get_tick_str((elapsed.as_millis() / 100) as u64);
                    format!("{entry} — {frame} {GENERATING}  {} s", elapsed.as_secs())
                }
                None => format!("{entry} — {status}"),
            };
            let width = printer.size.x;
            let text = if simple_suffix(&text, width).length == text.len() {
                text
            } else {
                let suffix = simple_suffix(&text, width.saturating_sub(1));
                format!("…{}", &text[text.len() - suffix.length..])
            };
            let line = StyledString::styled(text, Effect::Bold);
            let column = HAlign::Center.get_offset(line.width(), width);
            printer.print_styled((column, 0), &line);
        })
        .with_name("title");
    // Non-breaking spaces keep each shortcut together when the footer wraps.
    let footer = TextView::new(
        [
            "[Enter] Edit / Confirm",
            "[Esc] Back to tree",
            "[F2] Save & generate",
            "[F10] Quit",
        ]
        .map(|hint| hint.replace(' ', "\u{a0}"))
        .join("    "),
    );
    let margins = Margins::lrtb(2, 2, 0, 0);
    siv.add_fullscreen_layer(
        LinearLayout::vertical()
            .child(PaddedView::new(margins, title))
            .child(DummyView.fixed_height(1))
            .child(PaddedView::new(margins, options))
            .child(PaddedView::new(margins, separator))
            .child(details)
            .child(PaddedView::new(margins, footer)),
    );
    siv.clear_global_callbacks(Event::CtrlChar('c'));
    siv.set_on_pre_event_inner(EventTrigger::any(), move |event| match event {
        Event::Refresh | Event::WindowResize | Event::Exit => None,
        _ if generation.lock().unwrap().is_some() => Some(EventResult::with_cb(finish_generation)),
        Event::CtrlChar('c') => Some(EventResult::with_cb(Cursive::quit)),
        _ => None,
    });
    siv.set_on_pre_event(Event::Refresh, finish_generation);
    siv.add_global_callback(Key::F2, save);
    siv.add_global_callback(Key::F10, quit);
    siv.add_global_callback(Key::Esc, |s| {
        if s.screen().len() > 1 {
            s.pop_layer();
        } else {
            let row = selected(s);
            describe(s, row.as_deref());
            let _ = s.focus_name("options");
        }
    });
    refresh(&mut siv, &[]);
    let _ = siv.focus_name("options");
    siv.try_run().map_err(|error| error.to_string())?;
    Ok(siv.take_user_data::<Session>().unwrap().written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_and_resetting_a_child_preserves_the_optional_record() {
        let mut definitions = NickelValue::empty_record();
        let path = [
            PathPart::OptionalRecord("proxy".into()),
            PathPart::Field("port".into()),
        ];

        let port = EditValue::Nickel("3128".into()).into_nickel().unwrap();
        update(&mut definitions, &path, Some(port.clone()));
        assert_eq!(lookup(&definitions, &path), Some(&port));
        update(&mut definitions, &path, None);
        assert_eq!(lookup(&definitions, &path), None);
        assert_eq!(
            lookup(&definitions, &path[..1]),
            Some(&some(NickelValue::empty_record()))
        );
        update(&mut definitions, &path[..1], None);
        assert_eq!(definitions, NickelValue::empty_record());
    }
}
