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

Option = { description, type, value }
Output = { path, format, content }
```

- The editor builds `Definitions` from the saved edits, filling missing
  `meta.work_dir` and `meta.entry_path` with the absolute working directory
  and entry file path.
- `options` is a tree of editable options with their resolved values,
  including `meta.work_dir` and `meta.entry_path`. Each `type` has a `kind`
  of `bool`, `nat`, `string`, `list`, or `attrs`. Lists and maps also have
  an `element` type.
- `outputs` describes the files to generate. Relative paths resolve against
  `options.meta.work_dir.value`. The editor evaluates `content` at generation
  time. Format `text` writes a string verbatim. Formats `json`, `toml`, and
  `nickel` serialize the value.
