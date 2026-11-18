fun { config, lib } =>
  {
    options = {
      settings.qemu.vcpus = lib.mkOption { contract = std.number.Nat, default = 2 },
      settings.qemu.memory_mib = lib.mkOption { contract = std.number.Nat, default = 1024 },
      settings.boot.kernel_args =
        lib.mkOption {
          contract = Array String,
          default = [
            "root=/dev/vda",
            "ro",
            "rootfstype=erofs",
            "systemd.volatile=overlay",
            "console=ttyS0",
            "net.ifnames=0",
          ],
        },
      settings.boot.extra_kernel_args = lib.mkOption { contract = Array String, default = [] },
      kernel_args =
        lib.mkOption {
          contract = Array String,
          default = [],
          merge = std.array.flat_map (fun args => args),
        },
    },
    definitions.kernel_args = config.settings.boot.kernel_args,
  }
