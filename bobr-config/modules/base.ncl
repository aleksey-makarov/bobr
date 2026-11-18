fun { config, lib } =>
  let sorted_strings = fun lists =>
    std.array.flat_map (fun values => values) lists
    |> std.array.sort_dedup std.string.compare
  in
  {
    options = {
      settings.system.hostname =
        lib.mkOption {
          type = lib.types.string,
          default = "bobr",
          description = "Hostname of the guest system.",
        },
      settings.system.locale =
        lib.mkOption {
          type = lib.types.string,
          default = "C.UTF-8",
          description = "Default locale of the guest system.",
        },
      packages =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          merge = sorted_strings,
          description = "Packages included in the guest system, sorted and deduplicated.",
        },
      enabled_units =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          merge = sorted_strings,
          description = "Systemd units enabled in the guest system, sorted and deduplicated.",
        },
      files =
        lib.mkOption {
          type = lib.types.attrsOf lib.types.string,
          default = {},
          description = "Generated text files keyed by their paths relative to the guest root.",
        },
    },
    definitions = {
      packages = ["bash", "coreutils", "iproute2", "systemd", "tzdata"],
      files."etc/hostname" = "%{config.settings.system.hostname}\n",
      files."etc/locale.conf" = "LANG=%{config.settings.system.locale}\n",
    },
  }
