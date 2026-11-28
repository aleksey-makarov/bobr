let Module = import "lib/module.ncl" in
let meta = import "lib/meta.ncl" in
let machine =
  (import "modules/openssh.ncl")
  & (import "modules/weston.ncl")
  & (import "modules/timesyncd.ncl")
  & (import "modules/diagnostics.ncl")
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
          { path = "%{work_dir}/machine.json", format = "json", content = result.config },
        ]
        @ files,
    },
}
