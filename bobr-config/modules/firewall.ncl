fun { config, lib } =>
  let Port =
    lib.types.refine
      lib.types.nat
      (std.contract.from_predicate (fun value => value >= 1 && value <= 65535))
  in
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
    options = {
      settings.firewall.tcp_ports =
        lib.mkOption {
          type = lib.types.listOf Port,
          default = [],
          description = "Additional incoming TCP ports to allow.",
        },
      settings.firewall.udp_ports =
        lib.mkOption {
          type = lib.types.listOf Port,
          default = [],
          description = "Additional incoming UDP ports to allow.",
        },
      firewall.tcp_ports = port_list "TCP",
      firewall.udp_ports = port_list "UDP",
    },
    definitions = {
      firewall.tcp_ports = config.settings.firewall.tcp_ports,
      firewall.udp_ports = config.settings.firewall.udp_ports,
    },
  }
