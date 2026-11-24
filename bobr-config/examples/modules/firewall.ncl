fun { lib, .. } =>
  let Port = (import "port-type.ncl") lib.types in
  let port_list = fun protocol =>
    lib.mkOption {
      type = lib.types.listOf Port,
      default = [],
      merge = fun lists =>
        std.array.flat_map (fun ports => ports) lists
        |> std.array.sort_dedup std.number.compare,
      description = "Allowed incoming %{protocol} ports after merging all contributions.",
    }
  in
  {
    options.firewall = {
      tcp_ports = port_list "TCP",
      udp_ports = port_list "UDP",
    },
  }
