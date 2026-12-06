let plan = fun result =>
  result.outputs
  |> std.array.map (fun output =>
    let path = output.path | String in
    if std.string.is_match "^/" path then
      {
        include path,
        executable = std.record.get_or "executable" false output | Bool,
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
{ include plan }
