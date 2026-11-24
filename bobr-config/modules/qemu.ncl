fun { lib, .. } =>
  {
    options = {
      qemu.vcpus =
        lib.mkOption {
          type = lib.types.nat,
          default = 2,
          description = "Number of virtual CPUs allocated to the QEMU guest.",
        },
      qemu.memory_mib =
        lib.mkOption {
          type = lib.types.nat,
          default = 1024,
          description = "Memory allocated to the QEMU guest, in MiB.",
        },
      system.kernel_args =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          merge = std.array.flat_map (fun args => args),
          description = "Kernel arguments from modules, followed by machine-specific arguments.",
        },
    },
    definitions.system.kernel_args = [
      "root=/dev/vda",
      "ro",
      "rootfstype=erofs",
      "systemd.volatile=overlay",
      "console=ttyS0",
      "net.ifnames=0",
    ],
  }
