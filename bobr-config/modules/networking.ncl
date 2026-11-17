let Networking = {
  enable | Bool | default = true,
  interface | String | default = "eth0",
  dhcp | Bool | default = true,
  dns_servers | Array String | default = [],
}
in
{
  settings.networking | Networking = {},
  contributions.networking =
    let network = settings.networking in
    if network.enable then
      {
        enabled_units = ["systemd-networkd.service", "systemd-resolved.service"],
        udp_ports = if network.dhcp then [68, 546] else [],
        files."etc/systemd/network/20-wired.network" =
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
      }
    else
      {},
}
