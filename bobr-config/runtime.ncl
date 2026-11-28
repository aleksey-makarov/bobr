let evaluate = fun project { work_dir, entry_path } profile =>
  let ResolveWorkDir = std.contract.custom (fun _ directory =>
    'Ok (if std.string.is_match "^/" directory then directory else "%{work_dir}/%{directory}")
  ) in
  let defaults = {
    meta.work_dir | String | ResolveWorkDir | default = work_dir,
    meta.entry_path | default = entry_path,
  } in
  project.evaluate (defaults & profile)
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
{ include evaluate, include plan }
