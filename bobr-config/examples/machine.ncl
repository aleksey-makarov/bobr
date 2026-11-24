let core = import "core.ncl" in
let modules = [
  import "modules/base.ncl",
  import "modules/qemu.ncl",
  import "modules/networking.ncl",
  import "modules/firewall.ncl",
  import "modules/openssh.ncl",
  import "modules/weston.ncl",
  import "modules/timesyncd.ncl",
  import "modules/diagnostics.ncl",
]
in
{
  evaluate = fun definitions =>
    let result = core.evalModules (modules @ [ fun _ => { include definitions }]) in
    let work_dir = result.config.meta.work_dir in
    let files =
      result.config.system.files
      |> std.record.to_array
      |> std.array.map (fun { field, value } =>
        { path = "%{work_dir}/%{field}", format = "text", content = value }
      )
    in
    {
      options = result.options,
      outputs =
        [
          { path = "%{work_dir}/machine.json", format = "json", content = result.config },
        ]
        @ files,
    },
}
