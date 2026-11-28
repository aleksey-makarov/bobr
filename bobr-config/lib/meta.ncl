let Module = import "module.ncl" in
{
  Schema.meta.work_dir | String | doc "Working directory for this configuration.",
  Schema.meta.entry_path | String | doc "Entry file path available to project rules.",
  config = {},
} | Module
