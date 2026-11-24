let with_defaults = fun defaults definitions =>
  let meta = std.record.get_or "meta" {} definitions in
  let directory = std.record.get_or "work_dir" defaults.work_dir meta | String in
  let work_dir =
    if std.string.is_match "^/" directory then directory else "%{defaults.work_dir}/%{directory}"
  in
  let entry_path = std.record.get_or "entry_path" defaults.entry_path meta in
  let resolved =
    meta
    |> std.record.update "work_dir" work_dir
    |> std.record.update "entry_path" entry_path
  in
  std.record.update "meta" resolved definitions
in

let plan = fun result =>
  result.outputs
  |> std.array.map (fun output =>
    let path = output.path | String in
    if std.string.is_match "^/" path then
      {
        include path,
        content =
          if output.format == "text" then
            output.content | String
          else if output.format == "json" then
            std.serialize 'Json output.content ++ "\n"
          else if output.format == "toml" then
            std.serialize 'Toml output.content
          else
            std.fail_with "Unsupported output format `%{output.format}` for `%{path}`",
      }
    else
      std.fail_with "Output path must be absolute: %{std.serialize 'Json path}"
  )
in
{ include with_defaults, include plan }
