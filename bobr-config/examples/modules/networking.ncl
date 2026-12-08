let Module = import "../lib/module.ncl" in
let { FromProfile, Option } = import "../lib/option.ncl" in
let system = import "system.ncl" in
let firewall = import "firewall.ncl" in
(system & firewall & {
  Schema.networking
    | FromProfile
    | Option {
      interface | String | doc "Name of the guest interface managed by systemd-networkd." | default = "eth0",
      dhcp | Bool | doc "Obtain network configuration using DHCP." | default = true,
      dns_servers | Array String
        | doc "Static DNS servers. An empty list leaves DNS selection to the network configuration."
        | default = [],
    }
    | doc "Enable systemd-networkd and systemd-resolved in the guest."
    | default = 'Some {},

  config.system.enabled_units_contributions.networking =
    if config.networking == 'None then [] else ["systemd-networkd.service", "systemd-resolved.service"],

  config.firewall.udp_ports_contributions.networking = config.networking |> match {
    'None => [],
    'Some network => if network.dhcp then [68, 546] else [],
  },

  config.system.files_contributions = config.networking |> match {
    'None => {},
    'Some network => {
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
}) | Module
