let Module = import "../lib/module.ncl" in
{
  Schema.system = {
    hostname | String | doc "Hostname of the guest system." | default = "bobr",
    locale   | String | doc "Default locale of the guest system." | default = "C.UTF-8",
    packages | Array String | doc "Guest packages to install in addition to those supplied by modules." | default = [],
    packages_contributions | { _ : Array String } | not_exported | default = {},
    enabled_units | Array String | doc "Systemd units to enable in addition to those enabled by modules." | default = [],
    enabled_units_contributions | { _ : Array String } | not_exported | default = {},
    files | Array {
      path | String | doc "Path relative to the guest root." | default = "etc/custom.conf",
      content | String | doc "Text to write to the file." | default = "",
    } | doc "Additional guest files." | default = [],
    files_contributions | { _ : String } | not_exported | default = {},
  },

  config.system = {
    packages_contributions.base = ["bash", "coreutils", "iproute2", "systemd", "tzdata"],
    packages_contributions.profile = config.system.packages,
    enabled_units_contributions.profile = config.system.enabled_units,
    files_contributions =
      {
        "etc/hostname" = "%{config.system.hostname}\n",
        "etc/locale.conf" = "LANG=%{config.system.locale}\n",
      }
      & (config.system.files
        |> std.array.map (fun { path, content } => { field = path, value = content })
        |> std.record.from_array),
  },
} | Module
