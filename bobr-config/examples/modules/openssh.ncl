let Module = import "../lib/module.ncl" in
let { Option } = import "../lib/option.ncl" in
let system = import "system.ncl" in
let firewall = import "firewall.ncl" in
let Port = import "port-type.ncl" in
(system & firewall & {
  Schema.openssh
    | Option {
      open_firewall | Bool | doc "Allow incoming connections to the OpenSSH server through the firewall." | default = true,
      ports | Array {
        port | Port | doc "Port number." | default = 22,
      } | doc "TCP ports on which the OpenSSH server listens." | default = [{}],
    }
    | doc "Enable the OpenSSH server in the guest."
    | default = 'None,

  config.system = {
    packages_contributions.openssh = if config.openssh == 'None then [] else ["openssh"],
    enabled_units_contributions.openssh = if config.openssh == 'None then [] else ["sshd.service"],
    files_contributions = config.openssh |> match {
      'None => {},
      'Some ssh => {
        "etc/ssh/sshd_config" =
          let port_lines =
            ssh.ports
            |> std.array.map (fun { port } => "Port %{std.to_string port}\n")
            |> std.string.join ""
          in
          port_lines ++ "PasswordAuthentication no\nPermitRootLogin no\n",
      },
    },
  },

  config.firewall.tcp_ports_contributions.openssh = config.openssh |> match {
    'None => [],
    'Some ssh => if ssh.open_firewall then std.array.map (fun { port } => port) ssh.ports else [],
  },
}) | Module
