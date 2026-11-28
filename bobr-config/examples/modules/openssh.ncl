let { Module, .. } = import "../core.ncl" in
let system = import "system.ncl" in
let firewall = import "firewall.ncl" in
let Port = import "port-type.ncl" in
(system & firewall & {
  Schema.openssh = {
    enable | Bool | doc "Enable the OpenSSH server in the guest." | default = false,
    open_firewall | Bool | doc "Allow incoming connections to the OpenSSH server through the firewall." | default = true,
    ports | Array Port | doc "TCP ports on which the OpenSSH server listens." | default = [22],
  },

  config.system = {
    packages_contributions.openssh = if config.openssh.enable then ["openssh"] else [],
    enabled_units_contributions.openssh = if config.openssh.enable then ["sshd.service"] else [],
    files_contributions =
      let ssh = config.openssh in
      if ssh.enable then
        {
          "etc/ssh/sshd_config" =
            let port_lines =
              ssh.ports
              |> std.array.map (fun port => "Port %{std.to_string port}\n")
              |> std.string.join ""
            in
            port_lines ++ "PasswordAuthentication no\nPermitRootLogin no\n",
        }
      else
        {},
  },

  config.firewall.tcp_ports_contributions.openssh =
    if config.openssh.enable && config.openssh.open_firewall then config.openssh.ports else [],
}) | Module
