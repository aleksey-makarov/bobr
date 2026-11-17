let Weston = {
  enable | Bool | default = false,
  cursor_size | std.number.Nat | default = 16,
  cursor_theme | String | default = "Bibata-Modern-Classic",
}
in
{
  settings.weston | Weston = {},
  contributions.weston =
    let weston = settings.weston in
    if weston.enable then
      {
        packages = ["weston"],
        files."etc/xdg/weston/weston.ini" = "[shell]\ncursor-theme=%{weston.cursor_theme}\ncursor-size=%{std.to_string weston.cursor_size}\n",
      }
    else
      {},
}
