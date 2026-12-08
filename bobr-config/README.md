# bobr-config

A terminal configuration editor and file generator for Nickel projects.

Run `bobr-config --init-lib` in your project directory to create
`lib/module.ncl`, `lib/meta.ncl`, `lib/option.ncl`, and `lib/README.txt` from
the bundled library. The command fills in missing files and reports any
mismatches before writing.

Run `bobr-config [--work-dir DIR] project.ncl` to edit a configuration.
**Save and generate** writes the project's output files and saves edits to
the sibling `project.values.toml` when its values change. Reset removes an
explicit value for fields other than the two required launch paths.

Run `bobr-config --generate [--work-dir DIR] project.ncl` to generate using
saved values and defaults. The source checkout also supplies
`./bobr-config.sh [--work-dir DIR] project.ncl` for standalone Nickel.

All invocations resolve relative arguments from the launch directory and
create the profile at startup if needed. They fill missing
`meta.work_dir` and `meta.entry_path` with absolute paths.
`--work-dir` supplies a missing `meta.work_dir`, with the launch directory
as the default. The input argument selects the Nickel file to import.

Run the included example from the `bobr-config/` directory.
Delete the generated `examples/etc/` directory before each generation to
clear files from disabled modules.

```sh
bobr-config --work-dir examples examples/machine.ncl
bobr-config --generate --work-dir examples examples/machine.ncl
```

Both commands write `examples/machine.json` and the guest files from
`system.files_contributions` under `examples/etc/`.
Turn on `openssh` with **Set** to edit its ports and firewall setting.
In `machine.json`, enabled optional records appear as objects and disabled
ones as `null`.

## Nickel interface

The entry file exports `evaluate`.

```text
evaluate : Definitions -> { config: Record, outputs: Array Output }

Output = { path, format, content, executable? }
```

- The configurator passes the profile as `Definitions`. The shared `meta` module
  requires absolute paths for `meta.work_dir` and `meta.entry_path`.
- The editor reads fields and `| doc "…"` descriptions from `config`.
  It skips fields and branches marked `| not_exported` or with a merge
  priority above the profile's priority of zero, including `| force`.
  Use `| default` for values that a profile can override.
- The editor shows the saved value or the value from `config`. It edits
  booleans, numbers, strings, arrays, and dictionaries with a Nickel
  dictionary contract. Editable values must round-trip through TOML.
- Use `field | FromProfile | Option T` from `lib/option.ncl` for an editable
  optional record. The editor shows a **Set** checkbox and expands the record
  when checked. Use `'None` or `'Some {}` for the option's default, with
  defaults for needed fields in the payload contract.
- The profile uses `false` for an explicitly unset option and a table for a
  set option. An empty table enables the option with its defaults. The
  `FromProfile` contract converts these forms to Nickel variants after
  merging. Reset removes the selected override.
- `outputs` describes the files to generate. The project supplies an
  absolute `path` for each file. The generator creates missing parent
  directories and evaluates `content` at generation time. Format `text`
  writes a string verbatim. Formats `json` and `toml` serialize the value.
  `executable` is a boolean that defaults to `false`. Set it to `true` to
  grant execute permission to the file owner.
  A symbolic link at the output path is followed if its target exists and
  replaced if its target is missing.

## Module library

[`lib/module.ncl`](lib/module.ncl) supplies the `Module` contract.
[`lib/meta.ncl`](lib/meta.ncl) is a module that declares the launch paths.
Each module merges its dependencies with its own `Schema` and `config`
using Nickel's `&` and applies the `Module` contract. The entry file
[`examples/machine.ncl`](examples/machine.ncl) merges the selected modules,
the `meta` module, and the profile, then applies the contract to the result.

Run `nickel eval --field config examples/modules/openssh.ncl` to check the
module and its dependencies with their defaults, including hidden fields.

For each collection `x`, the editable field `x` holds the explicit values.
The hidden `x_contributions` record combines them with module contributions.
List contributions are keyed by contributor. Kernel argument contributions
carry an explicit `order`. The `system.files_contributions` record is keyed
by guest path and supplies the generated text files.
