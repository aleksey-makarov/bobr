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
    {
      options.meta = result.options.meta,
      options.settings = result.options.settings,
      outputs = [
        { path = "%{work_dir}/machine.json", format = "json", content = result.config },
        { path = "%{work_dir}/hostname.txt", format = "text", content = "%{result.config.settings.system.hostname}\n" },
      ],
    },
}
