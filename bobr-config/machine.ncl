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
let evaluate_machine = fun user_definitions =>
  core.evalModules (modules @ [ fun _ => { definitions = user_definitions }])
in
let saved = evaluate_machine (import "machine.toml") in
{
  config = saved.config,
  options = saved.options,
  # Accept the full set of user definitions from an in-memory edit session.
  evaluate | not_exported = evaluate_machine,
}
