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
  # Append machine-specific kernel arguments after the module contributions.
  fun { config, .. } => { definitions.kernel_args = config.settings.boot.extra_kernel_args },
]
in
{
  evaluate = fun user_definitions =>
    let result = core.evalModules (modules @ [ fun _ => { definitions = user_definitions }]) in
    {
      config = result.config,
      options.settings = result.options.settings,
    },
}
