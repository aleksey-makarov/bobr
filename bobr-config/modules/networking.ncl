fun { config, lib } =>
  let network = config.settings.networking in
  {
    options.settings.networking = {
      enable = lib.mkOption { contract = Bool, default = true },
      interface = lib.mkOption { contract = String, default = "eth0" },
      dhcp = lib.mkOption { contract = Bool, default = true },
      dns_servers = lib.mkOption { contract = Array String, default = [] },
    },
    definitions = {
      enabled_units = lib.mkIf network.enable ["systemd-networkd.service", "systemd-resolved.service"],
      firewall.udp_ports = lib.mkIf (network.enable && network.dhcp) [68, 546],
      files =
        lib.mkIf
          network.enable
          {
            "etc/systemd/network/20-wired.network" =
              let dhcp = if network.dhcp then "yes" else "no" in
              let dns_lines =
                network.dns_servers
                |> std.array.map (fun server => "DNS=%{server}\n")
                |> std.string.join ""
              in
              "[Match]\nName=%{network.interface}\n\n[Network]\nDHCP=%{dhcp}\n"
              ++ dns_lines
              ++ (
                if network.dhcp && dns_lines != "" then
                  "\n[DHCPv4]\nUseDNS=no\n\n[DHCPv6]\nUseDNS=no\n"
                else
                  ""
              ),
          },
    },
  }
