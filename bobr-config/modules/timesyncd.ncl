fun { config, lib } =>
  let timesyncd = config.settings.timesyncd in
  {
    options.settings.timesyncd = {
      enable = lib.mkOption { contract = Bool },
      servers = lib.mkOption { contract = Array String, default = ["pool.ntp.org"] },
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
