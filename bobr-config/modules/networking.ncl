fun { config, lib } =>
  let network = config.settings.networking in
  {
    options.settings.networking = {
      enable =
        lib.mkOption {
          type = lib.types.bool,
          default = true,
          description = "Enable systemd-networkd and systemd-resolved in the guest.",
        },
      interface =
        lib.mkOption {
          type = lib.types.string,
          default = "eth0",
          description = "Name of the guest interface managed by systemd-networkd.",
        },
      dhcp =
        lib.mkOption {
          type = lib.types.bool,
          default = true,
          description = "Obtain network configuration using DHCP.",
        },
      dns_servers =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          description = "Static DNS servers. An empty list leaves DNS selection to the network configuration.",
        },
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
