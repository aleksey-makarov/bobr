fun { config, lib } =>
  let Port =
    std.contract.from_predicate (fun value =>
      std.is_number value && std.number.is_integer value && value >= 1 && value <= 65535
    )
  in
  let port_list =
    lib.mkOption {
      contract = Array Port,
      default = [],
      merge = fun lists =>
        std.array.flat_map (fun ports => ports) lists
        |> std.array.sort_dedup std.number.compare,
    }
  in
  {
    options = {
      settings.firewall.tcp_ports = lib.mkOption { contract = Array Port, default = [] },
      settings.firewall.udp_ports = lib.mkOption { contract = Array Port, default = [] },
      firewall.tcp_ports = port_list,
      firewall.udp_ports = port_list,
    },
    definitions = {
      firewall.tcp_ports = config.settings.firewall.tcp_ports,
      firewall.udp_ports = config.settings.firewall.udp_ports,
    },
  }
