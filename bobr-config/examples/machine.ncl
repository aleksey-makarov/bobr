let Module = import "lib/module.ncl" in
let meta = import "lib/meta.ncl" in
let machine =
  (import "modules/openssh.ncl")
  & (import "modules/weston.ncl")
  & (import "modules/timesyncd.ncl")
  & (import "modules/diagnostics.ncl")
in
let rec to_json = fun value =>
  if std.is_record value then
    std.record.map (fun _ field => to_json field) value
  else if std.is_array value then
    std.array.map to_json value
  else
    value |> match {
      'None => null,
      'Some payload => to_json payload,
      other => other,
    }
in
{
  evaluate = fun definitions =>
    let result | Module = machine & meta & { config = definitions } in
    let work_dir = result.config.meta.work_dir in
    let files =
      result.config.system.files_contributions
      |> std.record.to_array
      |> std.array.map (fun { field, value } =>
        { path = "%{work_dir}/%{field}", format = "text", content = value }
      )
    in
    {
      config = result.config,
      outputs =
        [
          { path = "%{work_dir}/machine.json", format = "json", content = to_json result.config },
        ]
        @ files,
    },
}
