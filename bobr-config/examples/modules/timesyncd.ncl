let { Module, .. } = import "../core.ncl" in
let networking = import "networking.ncl" in
(networking & {
  Schema.timesyncd = {
    enable | Bool | doc "Enable systemd-timesyncd. Defaults to the networking setting.",
    servers | Array String | doc "NTP servers used by systemd-timesyncd." | default = ["pool.ntp.org"],
  },

  config.timesyncd.enable | default = config.networking.enable,
  config.system = {
    enabled_units_contributions.timesyncd = if config.timesyncd.enable then ["systemd-timesyncd.service"] else [],
    files_contributions =
      if config.timesyncd.enable then
        {
          "etc/systemd/timesyncd.conf.d/10-servers.conf" =
            "[Time]\nNTP=%{std.string.join " " config.timesyncd.servers}\n",
        }
      else
        {},
  },
}) | Module
