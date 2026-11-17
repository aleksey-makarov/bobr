let Firewall = {
  tcp_ports | Array std.number.Nat | default = [],
  udp_ports | Array std.number.Nat | default = [],
}
in
{
  settings.firewall | Firewall = {},
  contributions.firewall = settings.firewall,
}
