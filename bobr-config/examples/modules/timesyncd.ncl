let Module = import "../lib/module.ncl" in
let { FromProfile, Option } = import "../lib/option.ncl" in
let networking = import "networking.ncl" in
(networking & {
  Schema.timesyncd
    | FromProfile
    | Option {
      servers | Array String | doc "NTP servers used by systemd-timesyncd." | default = ["pool.ntp.org"],
    }
    | doc "Enable systemd-timesyncd. Defaults to the networking setting.",

  config.timesyncd | default = if config.networking == 'None then 'None else 'Some {},
  config.system = {
    enabled_units_contributions.timesyncd = if config.timesyncd == 'None then [] else ["systemd-timesyncd.service"],
    files_contributions = config.timesyncd |> match {
      'None => {},
      'Some clock => {
        "etc/systemd/timesyncd.conf.d/10-servers.conf" =
          "[Time]\nNTP=%{std.string.join " " clock.servers}\n",
      },
    },
  },
}) | Module
