let Port =
  std.contract.from_predicate (fun value =>
    std.is_number value && std.number.is_integer value && value >= 1 && value <= 65535
  )
in
let Contribution = {
  packages | Array String | default = [],
  kernel_args | Array String | default = [],
  tcp_ports | Array Port | default = [],
  udp_ports | Array Port | default = [],
  enabled_units | Array String | default = [],
  files | { _ : String } | default = {},
}
in
let Machine = {
  settings,
  contributions | { _ : Contribution },
}
in
let machine | Machine = import "machine.ncl" in
let parts = std.record.values machine.contributions in
let collect = fun select => std.array.flat_map select parts in
{
  settings = machine.settings,
  packages =
    collect (fun part => part.packages)
    |> std.array.sort_dedup std.string.compare,
  # Platform arguments come first, then module arguments, then machine overrides.
  kernel_args =
    machine.settings.boot.kernel_args
    @ collect (fun part => part.kernel_args)
    @ machine.settings.boot.extra_kernel_args,
  firewall = {
    tcp_ports =
      collect (fun part => part.tcp_ports)
      |> std.array.sort_dedup std.number.compare,
    udp_ports =
      collect (fun part => part.udp_ports)
      |> std.array.sort_dedup std.number.compare,
  },
  enabled_units =
    collect (fun part => part.enabled_units)
    |> std.array.sort_dedup std.string.compare,
  files = std.array.fold_left (fun files part => files & part.files) {} parts,
}
