# bobr-config

A terminal configuration editor and file generator for Nickel projects.

Run `bobr-config [--work-dir DIR] project.ncl` to edit a configuration.
**Save and generate** writes the project's output files and saves edits to
the sibling `project.values.toml` when its values change. Reset removes an
explicit value.

Run `./bobr-config.sh [--work-dir DIR] project.ncl` to generate with standalone
Nickel using the saved values or, if the profile is missing, the defaults.

Both commands resolve relative arguments from the launch directory.
`--work-dir` sets the default for `meta.work_dir`. The launch directory
supplies this default when the flag is omitted.

Run the included example from the `bobr-config/` directory with either command.
Delete the generated `examples/etc/` directory before each generation to
clear files from disabled modules.

```sh
./configure --work-dir examples examples/machine.ncl
./bobr-config.sh --work-dir examples examples/machine.ncl
```

Both commands write `examples/machine.json` and the guest files from
`system.files` under `examples/etc/`.

## Nickel interface

The entry file exports `evaluate`.

```text
evaluate : Definitions -> { options: OptionTree, outputs: Array Output }

Option = { description, type, value, default? }
Output = { path, format, content }
```

- The editor builds `Definitions` from the saved edits, filling missing
  `meta.work_dir` and `meta.entry_path` with the absolute working directory
  and entry file path.
- `options` is a tree of editable options with their resolved values,
  including `meta.work_dir` and `meta.entry_path`. Each `type` has a `kind`
  of `bool`, `nat`, `string`, `list`, or `attrs`. Lists and maps also have
  an `element` type.
- When an explicit user definition is absent, the editor starts with `default`
  if provided, or `value` otherwise. A merged list can use `default = []`
  while `value` contains the result of merging all contributions.
- `outputs` describes the files to generate. The project supplies an
  absolute `path` for each file. The generator creates missing parent
  directories and evaluates `content` at generation time. Format `text`
  writes a string verbatim. Formats `json` and `toml` serialize the value.
  A symbolic link at the output path is followed if its target exists and
  replaced if its target is missing.

## Module library

[`examples/machine.ncl`](examples/machine.ncl) uses `core.evalModules` and
exposes its entire option tree.
It supplies the profile definitions as the last module. Modules declare
options with `lib.mkOption`. Its optional `merge` function receives the
values of active definitions at the winning priority, in module order.
Without `merge`, definitions are combined with Nickel's `&` operator.
`mkOption.default` supplies the result when there are no active definitions.
The library checks the resulting value against the option's contract.
