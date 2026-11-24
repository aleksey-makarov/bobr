# bobr-config

A terminal configuration editor and file generator for Nickel projects.

Run `bobr-config project.ncl` to edit a configuration. **Save and generate**
saves explicit edits to the sibling `project.values.toml` and writes the
project's output files. Reset removes an explicit value.

Run `./export-machine.sh [project.ncl]` to generate with standalone Nickel.
The script uses the saved values, or module defaults if the file is absent.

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
  absolute `path` for each file. The editor evaluates `content` at generation
  time. Format `text` writes a string verbatim. Formats `json` and `toml`
  serialize the value.

## Module library

`machine.ncl` uses `core.evalModules` and exposes its entire option tree.
It supplies the profile definitions as the last module. Modules declare
options with `lib.mkOption`. Its optional `merge` function receives the
values of active definitions at the winning priority, in module order.
Without `merge`, definitions are combined with Nickel's `&` operator.
`mkOption.default` supplies the result when there are no active definitions.
The library checks the resulting value against the option's contract.
