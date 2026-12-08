# Getting Started

Recipes and build profiles are written in [Nickel](https://nickel-lang.org/).
Basic familiarity with the language will help you follow the examples below.

## Download the recipes

In your working directory, download the
[bobr-recipes](https://github.com/aleksey-makarov/bobr-recipes) release matching
your installed Bobr:

```sh
BOBR_VERSION="$(bobr --version | awk '{print $2}')"
curl -fLO "https://github.com/aleksey-makarov/bobr-recipes/archive/refs/tags/v${BOBR_VERSION}.tar.gz"
tar -xf "v${BOBR_VERSION}.tar.gz"
mv "bobr-recipes-${BOBR_VERSION}" bobr-recipes
```

## Configure a request

Use the store itself as the working directory. Check out the recipes there
under the name `bobr-recipes`, or create a symbolic link with that name.
Create `bobr.ncl` next to it:

```nickel
{
  evaluate = (import "bobr-recipes/config.ncl") {},
}
```

Open the editor with `bobr-config ./bobr.ncl`. Press **F2** to save and generate
and **F10** to exit. You can also generate directly from the saved values or
defaults:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
```

`bobr-config` saves values in `bobr.values.ncl`, alongside `bobr.ncl`. Its working
directory defaults to the current directory and identifies the store. Set
`bobr.build.goals` to an ordered array of package-set attributes. It defaults to
`["gzip_src"]` to fetch one source archive. Bobr puts the latest run's logs
under `logs/latest`. You can reuse the same request for subsequent runs.

Enter the values below in the editor or add the fields to the record in
`bobr.values.ncl`. Keep the `meta` fields initialized by `bobr-config`.

## Build and boot a QEMU system

Select the boot artifacts and read prebuilt objects from the public repository:

```nickel
{
  bobr.build.goals = ["qemu_image", "initrd", "linux_bzimage"],
  bobr.repositories.read = ["public"],
}
```

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
./run-qemu.sh
```

The boot artifacts are available through the `qemu-image`, `initrd`, and
`linux-bzimage` links in `object-refs/`. The QEMU runner needs an x86-64 Linux
host with access to `/dev/kvm` and `qemu-system-x86_64` and `mkfs.ext4` on
`PATH`.

The terminal becomes the guest's root console, with automatic login. Shut
down with `poweroff` or press **Ctrl-A, X** to exit QEMU. The script creates
`bobr-home.img` in the store on first launch, a persistent 1 GiB ext4 disk
for `/home`. Changes elsewhere are discarded on reboot.

## Build and boot a GNOME system

Select the GNOME image for both the build and the runner:

```nickel
{
  bobr.build.goals = ["qemu_gnome_image", "initrd", "linux_bzimage"],
  bobr.qemu.image = "gnome",
}
```

Generate, build, and run `./run-qemu.sh` as before. The desktop opens in
a window. Host QEMU needs SDL/OpenGL and virtio GPU with Venus, and the host
needs a working Vulkan driver.
See the [QEMU graphics requirements](https://www.qemu.org/docs/master/system/devices/virtio/virtio-gpu.html).

The plain and GNOME runners share `bobr-home.img`. Shut down one guest before
starting the other.

## Boot QEMU from a host bundle

You can also run programs built by Bobr on your host using a host bundle, which
packages a program with its runtime dependencies. Host bundles are still a proof
of concept, but `host_bundle_qemu` includes QEMU and the boot images, so no host
QEMU installation is needed. Access to `/dev/kvm` is still required.

Set `bobr.build.goals` to `["host_bundle_qemu"]`, then build and run from the store:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
object-refs/host-bundle-qemu/bin/bobr-run-qemu
```

The runner creates a persistent `home.img` in the current directory. Use `--help`
for options.

`host_bundle_qemu_gnome` is also available, but it is a large download and requires
a working Vulkan driver on the host.

## Build a specific target

List the available targets:

```sh
bobr-recipes/bin/bobr-list-pkgs.sh
```

Set `bobr.build.goals` to `["gzip"]`, then generate the request and build:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
```

Inspect its filesystem-tree manifest:

```sh
cat object-refs/gzip-1.14
```

The list shows the attribute used by `bobr.build.goals` and the recipe name used in
`object-refs/`.

The manifest lists paths, file metadata, and content hashes. Regular file contents
are stored separately in `fs-files/`, shared between trees with
identical files. The manifest itself does not contain those bytes.

For details, see [Filesystem trees](./FS_TREE.md).

## Reuse results from another local store

Set up a second store beside the store where you built `gzip`. Create
`bobr.ncl` and link to the same `bobr-recipes` checkout there. Set the following
values in the new store, substituting the name of the previous directory:

```nickel
{
  bobr.build.goals = ["gzip"],
  bobr.repositories = {
    read = ["previous"],
    providers.local = [{
      name = "previous",
      mappings = true,
      content = true,
      store = "../bobr-store",
      transfer = "hardlink",
    }],
  },
}
```

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
```

Bobr finds the build mapping in the previous store and imports the result
using hardlinks. Both stores must be on the same filesystem for `hardlink`.
Use `copy` to transfer content across filesystems.

## Add a recipe with an overlay

An overlay adds or changes recipes without editing `bobr-recipes`, following the
same model as Nix overlays. The package set is defined as a fixed point: recipes
refer to the final set, including all overlay changes. Each overlay receives
`final`, that final set, and `prev`, the set before this overlay, and returns the
fields to add or replace.

Create `overlay.ncl` beside `bobr.ncl`:

```nickel
fun final => fun prev => {
  greeting = {
    name = "greeting",
    tag = "Tree",
    config.tree.entries = [
      {
        type = "file",
        path = "etc/greeting.txt",
        text = "Hello from my overlay!\n",
        executable = false,
      },
    ],
    inputs = {},
  },
}
```

`tag` selects the builder; [`Tree` in Request](./REQUEST.md#tree) describes how
this builder creates files and directories from inline data.
The nested path makes the result a directory containing `etc/greeting.txt`.

In `bobr.ncl`, pass the overlay to `config.ncl`:

```nickel
{
  evaluate = (import "bobr-recipes/config.ncl") {
    overlays = [import "./overlay.ncl"],
  },
}
```

Set `bobr.build.goals` to `["greeting"]`. Build the new target and read the
resulting file:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
cat object-refs/greeting/etc/greeting.txt
```

Change `text` in the overlay and build again to update the file.

## Import a file into an fs-tree

Add another recipe inside the record returned by `overlay.ncl`, alongside
`greeting`:

```nickel
greeting = {
  # Keep the greeting recipe from the previous example.
},
greeting_tree = {
  name = "greeting-tree",
  tag = "FsTreeImport",
  config.install.rules = [
    {
      path = "**",
      attrs = {
        uid = 0,
        gid = 0,
        directory_mode = 0o755,
        regular_file_mode = 0o644,
        executable_file_mode = 0o755,
      },
    },
  ],
  inputs = { input = final.greeting },
},
```

[`FsTreeImport`](./REQUEST.md#fstreeimport) imports the directory into an fs-tree,
assigning root ownership and file mode `0644`. `final.greeting` refers to the
recipe from the final overlaid set.

Set `bobr.build.goals` to `["greeting_tree"]`, then build and inspect the manifest:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
cat object-refs/greeting-tree
```

The manifest records the `etc/greeting.txt` path, ownership, mode, and fs-file hash.
The file contents are stored separately in `fs-files/`.

The files in `fs-files/` already carry their required ownership and permissions.
Bobr can assemble a usable filesystem by hardlinking them into the layout
described by an fs-tree manifest.

## Compile a local program

Create `hello-src/` beside `bobr.ncl`, containing these two files.

`hello.c`:

```c
#include <stdio.h>

int main(void)
{
    puts("Hello from Bobr!");
    return 0;
}
```

`Makefile`:

```make
.RECIPEPREFIX := >

hello: hello.c
>$(CC) $(CFLAGS) -o $@ $<

install: hello
>mkdir -p /usr/bin
>install -m 0755 hello /usr/bin/hello

.PHONY: install
```

Record the source directory’s absolute path and content hash:

```sh
realpath hello-src > hello-source.path
bobr-fsobj-hash hello-src > hello-source.fsobj-hash
```

Create `hello.ncl` beside `bobr.ncl`:

```nickel
let hello_source = {
  name = "hello-source",
  tag = "Source",
  object_hash =
    std.string.trim (import "./hello-source.fsobj-hash" as 'Text),
  origin = {
    tag = "Path",
    path = std.string.trim (import "./hello-source.path" as 'Text),
  },
}
in
fun pkgs => {
  name = "hello",
  tag = "Makefile",
  deps = {
    build = [],
    runtime = [pkgs.c_runtime],
  },
  config = {},
  inputs.source = hello_source,
}
```

Add `hello = (import "./hello.ncl") final,` to the record returned by
`overlay.ncl` and set `bobr.build.goals` to `["hello"]`.

Build, inspect the stored sources, and read the resulting fs-tree manifest:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
ls object-refs/hello-source/
cat object-refs/hello
```

`hello-source` points to the source directory stored by Bobr; `hello` points to
the resulting fs-tree manifest.

The first compilation requires a substantial download of the build environment.
The recipe runs `make` and `make install`, producing an fs-tree containing
`/usr/bin/hello`.

After changing either source file, update the source hash before rebuilding:

```sh
bobr-fsobj-hash hello-src > hello-source.fsobj-hash
```

## Add a library dependency

A recipe’s result contains only the files installed by that recipe. Bobr does
not inspect compiled programs to infer their dependencies. `deps.build` adds
tools, headers, and libraries to the build environment; `deps.runtime` declares
what must accompany the result when it is included in a root filesystem.

Make `hello` use zlib by replacing `hello.c` with:

```c
#include <stdio.h>
#include <zlib.h>

int main(void)
{
    printf("Hello from Bobr with zlib %s!\n", zlibVersion());
    return 0;
}
```

Add `-lz` to the link command in `Makefile`:

```make
>$(CC) $(CFLAGS) -o $@ $< -lz
```

Then change `deps` in `hello.ncl`:

```nickel
deps = {
  build = [pkgs.zlib],
  runtime = [pkgs.c_runtime, pkgs.zlib],
},
```

`pkgs.zlib` in `build` provides `zlib.h` and the library used by the linker.
The entries in `runtime` cause the C runtime and zlib to accompany `hello` when
the next section adds it to the QEMU root filesystem.

Update the source hash and rebuild:

```sh
bobr-fsobj-hash hello-src > hello-source.fsobj-hash
bobr-config --generate ./bobr.ncl
bobr ./request.json
```

## Add the program to a QEMU system

Add these fields to the record returned by `overlay.ncl`:

```nickel
greeting = {
  # Keep the greeting recipe from the previous example.
},
greeting_tree = {
  # Keep the greeting_tree recipe from the previous example.
},
hello = (import "./hello.ncl") final,
qemu_rootfs = prev.qemu_rootfs & {
  inputs.hello = final.hello,
},
```

This adds `hello` and its runtime dependencies to the image’s root filesystem.

Set `bobr.build.goals` to `["qemu_image", "initrd", "linux_bzimage"]` and
`bobr.qemu.image` to `"plain"`. Rebuild the image and boot:

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
./run-qemu.sh
```

Allow several minutes (about six in a test run): changing the rootfs requires
downloading its constituent objects and repacking the EROFS image. In the guest,
run:

```sh
hello
```

It prints `Hello from Bobr with zlib 1.3.1!`; the version is the one selected
by the recipes.

## Rebuild world using repository sources

Set up a new store with its own `bobr.ncl` and `bobr-recipes`. Choose the
`world` goal and enable the public repository for content only:

```nickel
{
  bobr.build.goals = ["world"],
  bobr.repositories.read = ["public"],
  bobr.repositories.providers.public.mappings = false,
}
```

The repository supplies content whose hash is already known, such as source
archives. Bobr rebuilds packages and fetches missing sources from their
declared origins. The build uses a prebuilt bootstrap environment. To verify
source hashes independently, download the files from upstream and run
`bobr-fsobj-hash --mode=direct`. For non-executable files this gives the same
hash as `sha256sum`.

```sh
bobr-config --generate ./bobr.ncl
bobr ./request.json
```

Expect several gigabytes of downloads and many hours of compilation. `world`
builds all shipped images and host bundles.

## Build world without secondary stores

For a fresh build using upstream sources and local recipe files, set
`bobr.build.goals` to `["world"]` and `bobr.repositories.read` to `[]` in a new store.
Run the same generate and build commands. Subsequent runs reuse results in
that store.

## Publish a store

In the build store, set `bobr.publish.repository` to `"public"` or `"potato"`
and run `bobr-config --generate ./bobr.ncl`. The two publication scripts are
regenerated even when the name is empty, the default that disables publication.
The publication destination is independent of `bobr.repositories.read`.

After building, run `./repo_prepare.sh` on the build server. It uploads
immutable data and, if the repository state changes, writes
`candidate-master.public.cbor` or `candidate-master.potato.cbor`.
For a new bucket, `bobr.publish.create_bucket_if_missing = true` allows preparation
to initialize it.

Copy the candidate to a trusted signing host. Generate the scripts there with
the same `bobr.publish.repository`, set `bobr.publish.signing_key` to the private key
path on that host, then run `./repo_publish.sh /path/to/candidate.cbor`.
Review the proposed update at the confirmation prompt.

The scripts default to the AWS profile `bobr-public` or `bobr-potato`.
Use separate S3 identities for preparation and publication. Set `AWS_PROFILE`
to select a profile on either host. `bobr.publish.credentials_file` can set the
credentials file, and `AWS_SHARED_CREDENTIALS_FILE` takes precedence when
set. The `potato` preset expects its private CA certificate at
`.config/bobr/local-repository-ca.cert.pem` inside the store. Override it
with `bobr.repositories.providers.potato.remote.ca_bundle`.

See the [repository CLI](./REMOTE_REPOSITORY/CLI.md) for role permissions
and the low-level commands.

## Next steps

- [Concepts](./CONCEPTS.md) — content addressing, objects, keys, and recipes.
- [Request](./REQUEST.md) — the request format and the built-in builders.
- [Recipes in Nickel](./NICKEL.md) — authoring recipes.
- [HostBundle](./HOST_BUNDLE.md) — relocatable host-side application bundles.
- [Store](./STORE.md) — how results are stored, named, and reused.
