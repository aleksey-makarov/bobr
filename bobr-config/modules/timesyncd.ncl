let Timesyncd = {
  enable | Bool,
  servers | Array String | default = ["pool.ntp.org"],
}
in
{
  settings.networking,
  settings.timesyncd | Timesyncd = {
    enable | default = settings.networking.enable,
  },
  contributions.timesyncd =
    let timesyncd = settings.timesyncd in
    if timesyncd.enable then
      {
        enabled_units = ["systemd-timesyncd.service"],
        files."etc/systemd/timesyncd.conf.d/10-servers.conf" = "[Time]\nNTP=%{std.string.join " " timesyncd.servers}\n",
      }
    else
      {},
}
