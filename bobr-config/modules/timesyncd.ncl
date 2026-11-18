fun { config, lib } =>
  let timesyncd = config.settings.timesyncd in
  {
    options.settings.timesyncd = {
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
      settings.timesyncd.enable = lib.mkDefault config.settings.networking.enable,
      enabled_units = lib.mkIf timesyncd.enable ["systemd-timesyncd.service"],
      files =
        lib.mkIf
          timesyncd.enable
          {
            "etc/systemd/timesyncd.conf.d/10-servers.conf" = "[Time]\nNTP=%{std.string.join " " timesyncd.servers}\n",
          },
    },
  }
