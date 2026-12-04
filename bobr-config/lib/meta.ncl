let Module = import "module.ncl" in
let AbsolutePath =
  std.contract.from_validator (fun path =>
    if std.is_string path && std.string.is_match "^/" path then
      'Ok
    else
      'Error { message = "expected an absolute path" }
  )
in
{
  Schema.meta.work_dir | AbsolutePath | doc "Absolute working directory for this configuration.",
  Schema.meta.entry_path | AbsolutePath | doc "Absolute entry file path available to project rules.",
  config = {},
} | Module
