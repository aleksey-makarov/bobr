let { Module, .. } = import "../core.ncl" in
let Port = import "port-type.ncl" in
{
  Schema.firewall = {
    tcp_ports | Array Port | doc "TCP ports to open explicitly, in addition to ports opened by services." | default = [],
    tcp_ports_contributions | { _ : Array Port } | not_exported | default = {},
    udp_ports | Array Port | doc "UDP ports to open explicitly, in addition to ports opened by services." | default = [],
    udp_ports_contributions | { _ : Array Port } | not_exported | default = {},
  },

  config.firewall = {
    tcp_ports_contributions.profile = config.firewall.tcp_ports,
    udp_ports_contributions.profile = config.firewall.udp_ports,
  },
} | Module
