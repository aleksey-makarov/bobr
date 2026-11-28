let { Module, .. } = import "../core.ncl" in
let system = import "system.ncl" in
(system & {
  Schema.weston = {
    enable | Bool | doc "Include the Weston compositor and generate its configuration." | default = false,
    cursor_size | std.number.Nat | doc "Size of the Weston cursor, in pixels." | default = 16,
    cursor_theme | String | doc "Name of the cursor theme used by Weston." | default = "Bibata-Modern-Classic",
  },

  config.system = {
    packages_contributions.weston = if config.weston.enable then ["weston"] else [],
    files_contributions =
      let weston = config.weston in
      if weston.enable then
        {
          "etc/xdg/weston/weston.ini" = "[shell]\ncursor-theme=%{weston.cursor_theme}\ncursor-size=%{std.to_string weston.cursor_size}\n",
        }
      else
        {},
  },
}) | Module
