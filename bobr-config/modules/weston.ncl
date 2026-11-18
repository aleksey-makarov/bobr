fun { config, lib } =>
  let weston = config.settings.weston in
  {
    options.settings.weston = {
      enable = lib.mkOption { contract = Bool, default = false },
      cursor_size = lib.mkOption { contract = std.number.Nat, default = 16 },
      cursor_theme = lib.mkOption { contract = String, default = "Bibata-Modern-Classic" },
    },
    definitions = {
      packages = lib.mkIf weston.enable ["weston"],
      files =
        lib.mkIf
          weston.enable
          {
            "etc/xdg/weston/weston.ini" = "[shell]\ncursor-theme=%{weston.cursor_theme}\ncursor-size=%{std.to_string weston.cursor_size}\n",
          },
    },
  }
