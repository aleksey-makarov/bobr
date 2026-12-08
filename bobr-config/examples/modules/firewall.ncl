let Module = import "../lib/module.ncl" in
let Port = import "port-type.ncl" in
let OpenPort = { port | Port | doc "Port number." | default = 1 } in
let port_numbers = std.array.map (fun { port } => port) in
{
  Schema.firewall = {
    tcp_ports | Array OpenPort | doc "TCP ports to open explicitly, in addition to ports opened by services." | default = [],
    tcp_ports_contributions | { _ : Array Port } | not_exported | default = {},
    udp_ports | Array OpenPort | doc "UDP ports to open explicitly, in addition to ports opened by services." | default = [],
    udp_ports_contributions | { _ : Array Port } | not_exported | default = {},
  },

  config.firewall = {
    tcp_ports_contributions.profile = port_numbers config.firewall.tcp_ports,
    udp_ports_contributions.profile = port_numbers config.firewall.udp_ports,
  },
} | Module
