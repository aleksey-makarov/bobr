let Module = import "../lib/module.ncl" in
let { FromProfile, Option } = import "../lib/option.ncl" in
let system = import "system.ncl" in
(system & {
  Schema.weston
    | FromProfile
    | Option {
      cursor_size | std.number.Nat | doc "Size of the Weston cursor, in pixels." | default = 16,
      cursor_theme | String | doc "Name of the cursor theme used by Weston." | default = "Bibata-Modern-Classic",
    }
    | doc "Include the Weston compositor and generate its configuration."
    | default = 'None,

  config.system = {
    packages_contributions.weston = if config.weston == 'None then [] else ["weston"],
    files_contributions = config.weston |> match {
      'None => {},
      'Some weston => {
        "etc/xdg/weston/weston.ini" =
          "[shell]\ncursor-theme=%{weston.cursor_theme}\ncursor-size=%{std.to_string weston.cursor_size}\n",
      },
    },
  },
}) | Module
