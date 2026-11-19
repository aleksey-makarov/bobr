# bobr-config

A terminal configuration editor for Nickel module sets.

Run `./configure machine.ncl` with Python 3.11 or newer and `nickel` on
`PATH`. Use the arrow keys and Enter to navigate and edit. Press `r` to
reset the selected option, `?` for its description, `p` to preview the
resolved configuration, `s` to save and exit, or `q` to quit.

Run `./export-machine.sh` to export the example machine to `machine.json`.

The Rust CLI embeds Nickel. To export with it, run
`cargo run -- --export machine.ncl` from this directory.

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
