fun { config, lib } =>
  let cfg = config.timesyncd in
  {
    options.timesyncd = {
      enable =
        lib.mkOption {
          type = lib.types.bool,
          description = "Enable systemd-timesyncd. Defaults to the networking setting.",
        },
      servers =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = ["pool.ntp.org"],
          description = "NTP servers used by systemd-timesyncd.",
        },
    },
    definitions = {
      timesyncd.enable = lib.mkDefault config.networking.enable,
      system.enabled_units = lib.mkIf cfg.enable ["systemd-timesyncd.service"],
      system.files =
        lib.mkIf
          cfg.enable
          {
            "etc/systemd/timesyncd.conf.d/10-servers.conf" = "[Time]\nNTP=%{std.string.join " " cfg.servers}\n",
          },
    },
  }
