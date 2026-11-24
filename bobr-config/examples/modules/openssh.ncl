fun { config, lib } =>
  let ssh = config.openssh in
  let Port = (import "port-type.ncl") lib.types in
  {
    options.openssh = {
      enable =
        lib.mkOption {
          type = lib.types.bool,
          default = false,
          description = "Enable the OpenSSH server in the guest.",
        },
      open_firewall =
        lib.mkOption {
          type = lib.types.bool,
          default = true,
          description = "Allow incoming connections to the OpenSSH server through the firewall.",
        },
      ports =
        lib.mkOption {
          type = lib.types.listOf Port,
          default = [22],
          description = "TCP ports on which the OpenSSH server listens.",
        },
    },
    definitions = {
      system.packages = lib.mkIf ssh.enable ["openssh"],
      system.enabled_units = lib.mkIf ssh.enable ["sshd.service"],
      firewall.tcp_ports = lib.mkIf (ssh.enable && ssh.open_firewall) ssh.ports,
      system.files =
        lib.mkIf
          ssh.enable
          {
            "etc/ssh/sshd_config" =
              let port_lines =
                ssh.ports
                |> std.array.map (fun port => "Port %{std.to_string port}\n")
                |> std.string.join ""
              in
              port_lines ++ "PasswordAuthentication no\nPermitRootLogin no\n",
          },
    },
  }
