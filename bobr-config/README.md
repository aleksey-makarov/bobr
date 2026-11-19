# bobr-config

A terminal configuration editor for Nickel module sets.

Run `cargo run --locked -- machine.ncl` from this directory. Use the arrow
keys to select an option and Enter to focus its editor or apply an edit.
Enter lists and maps as JSON. Use the Reset button to remove the selected
user value. Press F5 to preview the resolved configuration, F2 to save and
exit, or F10 to quit.

The Rust CLI embeds Nickel. To print the resolved JSON without opening the
editor, run `cargo run --locked -- --export machine.ncl`.

The Python prototype is available as `./configure machine.ncl` with Python
3.11 or newer and `nickel` on `PATH`. Its export wrapper is
`./export-machine.sh`.

## Configuration interface

The editor takes a Nickel file such as `machine.ncl`. Importing that file must
return a record with this function:

```text
evaluate : Definitions -> { options: OptionTree, config: Config }
```

- `Definitions` is a nested record of all explicit user values for the current
  session. Omitted fields are resolved by the modules.
- `options` is a tree of editable option declarations. Each leaf has a string
  `description` and a `type` descriptor. The descriptor has a `kind` of
  `bool`, `nat`, `string`, `list`, or `attrs`. Lists and string-keyed maps
  also have an `element` descriptor.
- `config` is the resolved configuration. Each option's current value is
  available at the same path in `config` as its declaration in `options`.
  The configuration can also contain derived values.

The Nickel entry file selects the modules and imports the code that evaluates
them. See [machine.ncl](machine.ncl) for an example.

## Saved values

The editor reads and writes a sibling TOML file with the same basename, such
as [machine.toml](machine.toml) for `machine.ncl`. A missing file starts with
empty `Definitions`. The editor reevaluates after each accepted edit and
saves only explicit user values. Resetting an option removes its definition.
