fun { config, lib } =>
  let diagnostics = config.settings.diagnostics in
  {
    options.settings.diagnostics = {
      enable = lib.mkOption { contract = Bool, default = false },
      verbose_boot = lib.mkOption { contract = Bool, default = false },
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
