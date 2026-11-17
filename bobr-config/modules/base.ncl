let System = {
  hostname | String | default = "bobr",
  locale | String | default = "C.UTF-8",
}
in
{
  settings.system | System = {},
  contributions.base = {
    packages = ["bash", "coreutils", "iproute2", "systemd", "tzdata"],
    files."etc/hostname" = "%{settings.system.hostname}\n",
    files."etc/locale.conf" = "LANG=%{settings.system.locale}\n",
  },
}
