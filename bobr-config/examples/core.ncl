{
  Schema | not_exported = {
    meta.work_dir | String | doc "Working directory for this configuration.",
    meta.entry_path | String | doc "Entry file path available to project rules.",
  },
  config | Schema,
}
