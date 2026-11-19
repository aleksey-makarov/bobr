fun { config, lib } =>
  {
    options = {
      settings.qemu.vcpus =
        lib.mkOption {
          type = lib.types.nat,
          default = 2,
          description = "Number of virtual CPUs allocated to the QEMU guest.",
        },
      settings.qemu.memory_mib =
        lib.mkOption {
          type = lib.types.nat,
          default = 1024,
          description = "Memory allocated to the QEMU guest, in MiB.",
        },
      settings.boot.kernel_args =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          description = "Base kernel arguments supplied by the QEMU profile.",
          default = [
            "root=/dev/vda",
            "ro",
            "rootfstype=erofs",
            "systemd.volatile=overlay",
            "console=ttyS0",
            "net.ifnames=0",
          ],
        },
      settings.boot.extra_kernel_args =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          description = "Machine-specific kernel arguments, appended after module contributions.",
        },
      kernel_args =
        lib.mkOption {
          type = lib.types.listOf lib.types.string,
          default = [],
          merge = fun contributions =>
            std.array.flat_map (fun args => args) contributions
            @ config.settings.boot.extra_kernel_args,
          description = "Kernel arguments from modules, followed by machine-specific arguments.",
        },
    },
    definitions.kernel_args = config.settings.boot.kernel_args,
  }
