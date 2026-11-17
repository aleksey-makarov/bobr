let Diagnostics = {
  enable | Bool | default = false,
  verbose_boot | Bool | default = false,
}
in
{
  settings.diagnostics | Diagnostics = {},
  contributions.diagnostics =
    let diagnostics = settings.diagnostics in
    {
      packages = if diagnostics.enable then ["iproute2", "procps_ng", "vim"] else [],
      kernel_args =
        if diagnostics.verbose_boot then
          [
            "systemd.log_level=debug",
            "systemd.show_status=1",
          ]
        else
          [],
    },
}
