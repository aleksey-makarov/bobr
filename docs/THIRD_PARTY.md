# Third-party code in bobr-config

The static `bobr-config` executable uses Malachite through its embedded
Nickel interpreter. The Malachite crates and their use in this executable
are covered by the [GNU LGPL v3](third-party-licenses/LICENSE-LGPL-3.0), which
incorporates the [GNU GPL v3](third-party-licenses/LICENSE-GPL-3.0). The
`bitmaps` and `imbl-sized-chunks` crates are covered by
[MPL 2.0](third-party-licenses/LICENSE-MPL-2.0).
The musl build uses [mimalloc 3.7.2](https://github.com/microsoft/mimalloc/tree/v3.7.2)
under the [MIT license](third-party-licenses/LICENSE-MIT-mimalloc).

<!-- release-source -->

For a published binary, use the matching Git tag shown in the archive's
top-level directory. The [release page](https://github.com/aleksey-makarov/bobr/releases)
provides a source archive for each tag. The source archive includes `Cargo.lock`.
With `--locked`, Cargo uses the versions recorded in `Cargo.lock`, including
the pinned mimalloc Git revision. The other libraries listed above are
available from crates.io.

- Malachite 0.9.2
  ([malachite](https://static.crates.io/crates/malachite/malachite-0.9.2.crate),
  [malachite-base](https://static.crates.io/crates/malachite-base/malachite-base-0.9.2.crate),
  [malachite-float](https://static.crates.io/crates/malachite-float/malachite-float-0.9.2.crate),
  [malachite-nz](https://static.crates.io/crates/malachite-nz/malachite-nz-0.9.2.crate),
  [malachite-q](https://static.crates.io/crates/malachite-q/malachite-q-0.9.2.crate)).
- [bitmaps 3.2.1](https://static.crates.io/crates/bitmaps/bitmaps-3.2.1.crate)
- [imbl-sized-chunks 0.1.3](https://static.crates.io/crates/imbl-sized-chunks/imbl-sized-chunks-0.1.3.crate)

To build the static editor, use the Rust toolchain from the tagged
`.github/workflows/release.yml`, with the `x86_64-unknown-linux-musl` target
and `musl-gcc` installed. Run the build from the extracted Bobr source directory.

```sh
CC_x86_64_unknown_linux_musl=musl-gcc \
  cargo build --profile config-release --locked --target x86_64-unknown-linux-musl -p bobr-config
target/x86_64-unknown-linux-musl/config-release/bobr-config --help
```

To rebuild with a modified Malachite crate, extract its `.crate` archive
in a sibling directory and edit the library source there. Keep its crate
name and version. In the top-level Bobr `Cargo.toml`, add a
`[patch.crates-io]` entry for each modified crate. This entry selects the
local copy of `malachite-base`.

```toml
[patch.crates-io]
malachite-base = { path = "../malachite-base-0.9.2" }
```

Repeat the build without `--locked` so Cargo can record the local crate in
the lockfile of this source copy. Run the resulting `bobr-config` by its path
or copy it into your installation directory.
