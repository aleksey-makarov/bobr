{
  Schema.diagnostics = {
    enable | Bool | doc "Include troubleshooting tools in the guest." | default = false,
    verbose_boot | Bool | doc "Show systemd service status and enable debug logging during boot." | default = false,
  },

  config.system = {
    packages_contributions.diagnostics =
      if config.diagnostics.enable then ["iproute2", "procps_ng", "vim"] else [],
    kernel_args_contributions.diagnostics = {
      order = 200,
      values =
        if config.diagnostics.verbose_boot then
          ["systemd.log_level=debug", "systemd.show_status=1"]
        else
          [],
    },
  },
}
