let Qemu = {
  vcpus | std.number.Nat | default = 2,
  memory_mib | std.number.Nat | default = 1024,
}
in
let Boot = {
  kernel_args | Array String | default = [
    "root=/dev/vda",
    "ro",
    "rootfstype=erofs",
    "systemd.volatile=overlay",
    "console=ttyS0",
    "net.ifnames=0",
  ],
  extra_kernel_args | Array String | default = [],
}
in
{
  settings.qemu | Qemu = {},
  settings.boot | Boot = {},
}
