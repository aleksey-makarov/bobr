let OpenSSH = {
  enable | Bool | default = false,
  open_firewall | Bool | default = true,
  ports | Array std.number.Nat | default = [22],
}
in
{
  settings.openssh | OpenSSH = {},
  contributions.openssh =
    let ssh = settings.openssh in
    if ssh.enable then
      {
        packages = ["openssh"],
        enabled_units = ["sshd.service"],
        tcp_ports = if ssh.open_firewall then ssh.ports else [],
        files."etc/ssh/sshd_config" =
          let port_lines =
            ssh.ports
            |> std.array.map (fun port => "Port %{std.to_string port}\n")
            |> std.string.join ""
          in
          port_lines ++ "PasswordAuthentication no\nPermitRootLogin no\n",
      }
    else
      {},
}
