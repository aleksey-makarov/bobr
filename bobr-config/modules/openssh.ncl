fun { config, lib } =>
  let ssh = config.settings.openssh in
  {
    options.settings.openssh = {
      enable = lib.mkOption { contract = Bool, default = false },
      open_firewall = lib.mkOption { contract = Bool, default = true },
      ports = lib.mkOption { contract = Array std.number.Nat, default = [22] },
    },
    definitions = {
      packages = lib.mkIf ssh.enable ["openssh"],
      enabled_units = lib.mkIf ssh.enable ["sshd.service"],
      firewall.tcp_ports = lib.mkIf (ssh.enable && ssh.open_firewall) ssh.ports,
      files =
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
