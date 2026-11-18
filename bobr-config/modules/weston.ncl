fun { config, lib } =>
  let weston = config.settings.weston in
  {
    options.settings.weston = {
      enable =
        lib.mkOption {
          type = lib.types.bool,
          default = false,
          description = "Include the Weston compositor and generate its configuration.",
        },
      cursor_size =
        lib.mkOption {
          type = lib.types.nat,
          default = 16,
          description = "Size of the Weston cursor, in pixels.",
        },
      cursor_theme =
        lib.mkOption {
          type = lib.types.string,
          default = "Bibata-Modern-Classic",
          description = "Name of the cursor theme used by Weston.",
        },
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
