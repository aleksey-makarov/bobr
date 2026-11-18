let core = import "core.ncl" in
core.evalModules [
  import "modules/base.ncl",
  import "modules/qemu.ncl",
  import "modules/networking.ncl",
  import "modules/firewall.ncl",
  import "modules/openssh.ncl",
  import "modules/weston.ncl",
  import "modules/timesyncd.ncl",
  import "modules/diagnostics.ncl",
  fun { config, .. } =>
    {
      definitions = {
        settings.system.hostname = "bobr-lab",
        settings.qemu.memory_mib = 2048,
        settings.boot.extra_kernel_args = ["panic=5", "loglevel=5"],

        kernel_args = config.settings.boot.extra_kernel_args,

        settings.networking.dns_servers = ["9.9.9.9", "149.112.112.112"],
        settings.openssh.enable = true,
        settings.openssh.ports = [2222, 2200],
        # The manual policy overlaps the ports opened by SSH and DHCP.
        settings.firewall.tcp_ports = [2222, 8443],
        settings.firewall.udp_ports = [546],

        settings.weston.enable = true,
        settings.weston.cursor_size = 24,
        settings.timesyncd.servers = ["time.cloudflare.com", "time.google.com"],
        settings.diagnostics.enable = true,
        settings.diagnostics.verbose_boot = true,
      },
    },
]
