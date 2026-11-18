fun { config, lib } =>
  let diagnostics = config.settings.diagnostics in
  {
    options.settings.diagnostics = {
      enable =
        lib.mkOption {
          type = lib.types.bool,
          default = false,
          description = "Include troubleshooting tools in the guest.",
        },
      verbose_boot =
        lib.mkOption {
          type = lib.types.bool,
          default = false,
          description = "Show systemd service status and enable debug logging during boot.",
        },
    },
    definitions = {
      packages = lib.mkIf diagnostics.enable ["iproute2", "procps_ng", "vim"],
      kernel_args =
        lib.mkIf
          diagnostics.verbose_boot
          [
            "systemd.log_level=debug",
            "systemd.show_status=1",
          ],
    },
  }
