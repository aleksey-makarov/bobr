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
  fun { lib, .. } =>
    {
      options.meta.work_dir =
        lib.mkOption {
          type = lib.types.string,
          description = "Directory for generated files. Relative paths start at the launch directory.",
        },
      options.meta.entry_path =
        lib.mkOption {
          type = lib.types.string,
          description = "Entry file path available to project rules.",
        },
    },
]
in
{
  evaluate = fun user_definitions =>
    let result = core.evalModules (modules @ [ fun _ => { definitions = user_definitions }]) in
    {
      options.meta = result.options.meta,
      options.settings = result.options.settings,
      outputs = [
        { path = "machine.json", format = "json", content = result.config },
        { path = "hostname.txt", format = "text", content = "%{result.config.settings.system.hostname}\n" },
      ],
    },
}
