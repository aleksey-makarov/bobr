let { Module, .. } = import "../core.ncl" in
{
  Schema.qemu = {
    vcpus | std.number.Nat | doc "Number of virtual CPUs allocated to the QEMU guest." | default = 2,
    memory_mib | std.number.Nat | doc "Memory allocated to the QEMU guest, in MiB." | default = 1024,
  },
  Schema.system = {
    kernel_args | Array String | doc "Additional kernel arguments to pass to the guest." | default = [],
    kernel_args_contributions
      | { _ : { order | Number, values | Array String } }
      | not_exported
      | default = {},
  },

  config.system = {
    kernel_args_contributions.qemu = {
      order = 100,
      values = [
        "root=/dev/vda",
        "ro",
        "rootfstype=erofs",
        "systemd.volatile=overlay",
        "console=ttyS0",
        "net.ifnames=0",
      ],
    },
    kernel_args_contributions.profile = { order = 300, values = config.system.kernel_args },
  },
} | Module
