fun { config, lib } =>
  let sorted_strings = fun lists =>
    std.array.flat_map (fun values => values) lists
    |> std.array.sort_dedup std.string.compare
  in
  {
    options = {
      settings.system.hostname = lib.mkOption { contract = String, default = "bobr" },
      settings.system.locale = lib.mkOption { contract = String, default = "C.UTF-8" },
      packages = lib.mkOption { contract = Array String, default = [], merge = sorted_strings },
      enabled_units = lib.mkOption { contract = Array String, default = [], merge = sorted_strings },
      files = lib.mkOption { contract = { _ : String }, default = {} },
    },
    definitions = {
      packages = ["bash", "coreutils", "iproute2", "systemd", "tzdata"],
      files."etc/hostname" = "%{config.settings.system.hostname}\n",
      files."etc/locale.conf" = "LANG=%{config.settings.system.locale}\n",
    },
  }
