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

let json_tokens = std.string.find_all m%%"\\u[0-9a-fA-F]{4}|\\.|%\{|%|[^\\%]+"%% in
# Reuse JSON quoting, adapting its escapes and protecting Nickel interpolation.
let quote = fun value =>
  std.serialize 'Json value
  |> json_tokens
  |> std.array.map (fun { matched, .. } =>
    matched
    |> match {
      "\%{" => m%%"\%{"%%,
      "\\b" => "\\x08",
      "\\f" => "\\x0c",
      _ if std.string.is_match m%"^\\u"% matched =>
        "\\u{" ++ std.string.substring 2 6 matched ++ "}",
      _ => matched,
    }
  )
  |> std.string.join ""
in

let rec digits = fun natural =>
  let last = natural % 10 in
  if natural < 10 then
    std.to_string last
  else
    digits ((natural - last) / 10) ++ std.to_string last
in

# Nickel numbers are exact rationals. Keep their precision in the generated source.
let rec fraction = fun number =>
  let whole = std.number.floor number in
  if number == whole then
    { numerator = whole, denominator = 1 }
  else
    let rest = fraction (1 / (number - whole)) in
    {
      numerator = whole * rest.numerator + rest.denominator,
      denominator = rest.numerator,
    }
in

let number_source = fun number =>
  let { numerator, denominator } = fraction (std.number.abs number) in
  let signed = (if number < 0 then "-" else "") ++ digits numerator in
  if denominator == 1 then signed else "(%{signed} / %{digits denominator})"
in

# Mapping preserves field metadata, so JSON export can select the field names
# without forcing the values or losing their Nickel types.
let exported_fields = fun record =>
  record
  |> std.record.map (fun _ _ => true)
  |> std.serialize 'Json
  |> std.deserialize 'Json
  |> std.record.fields
in

let rec nickel_source = fun indent value =>
  std.typeof value
  |> match {
    'String => quote value,
    'Bool => std.to_string value,
    'Number => number_source value,
    'Array => "[%{value |> std.array.map (nickel_source indent) |> std.string.join ", "}]",
    'Record =>
      let nested = indent ++ "  " in
      let fields =
        value
        |> exported_fields
        |> std.array.map (fun field =>
          "%{nested}%{quote field} = %{nickel_source nested value."%{field}"},\n"
        )
        |> std.string.join ""
      in
      if fields == "" then "{}" else "{\n%{fields}%{indent}}",
    'Enum =>
      let enum = std.enum.to_tag_and_arg value in
      let tag = "'" ++ quote enum.tag in
      if std.record.has_field "arg" enum then
        "%{tag} (%{nickel_source indent enum.arg})"
      else
        tag,
    _ if value == null => "null",
    kind => std.fail_with "Cannot serialize Nickel value of type %{std.to_string kind}",
  }
in

let plan = fun result =>
  {
    work_dir = result.options.meta.work_dir.value | String,
    files =
      result.outputs
      |> std.array.map (fun output =>
        {
          path = output.path | String,
          content =
            if output.format == "text" then
              output.content | String
            else if output.format == "json" then
              std.serialize 'Json output.content ++ "\n"
            else if output.format == "toml" then
              std.serialize 'Toml output.content
            else if output.format == "nickel" then
              nickel_source "" output.content ++ "\n"
            else
              std.fail_with "Unsupported output format `%{output.format}` for `%{output.path}`",
        }
      ),
  }
in
{ include with_defaults, include plan }
