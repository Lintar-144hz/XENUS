# Native Installation

XENUS ships a small Rust installation manager, `xenus-installer`. It replaces
the old shell-only `make install` logic: file copies are atomic, modes are set
explicitly, a checksummed manifest is written, and uninstall removes only files
that the manager owns.

There is no installation daemon, no systemd unit and no first-boot service.

## Standard installation

```sh
make
sudo make install
xenus
```

The default prefix is `/usr`, so the command is installed at
`/usr/bin/xenus`. `/usr/bin` is on the default `PATH` of Ubuntu and Fedora
(including their ARM64 PRoot images), so a new shell finds `xenus` without any
manual profile edit. A reinstall is idempotent and also repairs a stale
`/usr/bin/xenus` symlink or wrong mode.

`make install` builds and runs `rust/installer/target/release/xenus-installer`;
it never writes into `~/.config`, `~/.local/share` or `~/.cache`.

### Options

```sh
make INSTALL_DEV=0 install          # runtime only, no headers/static libs
make PREFIX=/usr/local install      # alternate prefix
make DESTDIR=/tmp/stage install     # staged packaging install
make UNINSTALL_FORCE=1 uninstall    # remove modified manager-owned files
```

`DESTDIR` is a staging root only. The manifest records logical paths such as
`/usr/bin/xenus`, so a package can move the staged tree into the real root.

`PREFIX`, `BINDIR`, `LIBDIR`, `INCDIR` and `SHAREDIR` are passed through to the
manager. If an alternate prefix is used, pass the same values to `uninstall`.

## Installed layout

| Path | Mode | Contents |
|---|---:|---|
| `/usr/bin/xenus` | 0755 | desktop binary |
| `/usr/bin/xenus-bios`, `xfirm`, `xrecovery` | 0755 | setup and recovery tools |
| `/usr/bin/xenus-installer` | 0755 | native manager (reinstall/uninstall) |
| `/usr/share/xenus/config.sample` | 0644 | annotated default configuration |
| `/usr/share/xenus/docs/` | 0644 | README, license and native docs |
| `/usr/share/xenus/.install-manifest` | 0644 | owned files, modes, sizes, hashes |
| `/usr/include/xenus/*.h` | 0644 | public headers (`INSTALL_DEV=1`) |
| `/usr/lib/libxenusapp.a` | 0644 | App API static library (`INSTALL_DEV=1`) |
| `/usr/lib/libxenusucore.a` | 0644 | UCore static library (`INSTALL_DEV=1`) |

The configuration sample is a system resource. The running desktop still uses
`~/.config/xenus/config`; if that file does not exist, built-in defaults are
used. Installation never creates or overwrites it.

## Direct manager use

The installed manager can reinstall or uninstall without the source tree:

```sh
sudo xenus-installer status
sudo xenus-installer uninstall
sudo xenus-installer install
```

When reinstalling from a source tree, run:

```sh
sudo /usr/bin/xenus-installer install --source /path/to/xenus
```

## Safe uninstall

```sh
sudo make uninstall
```

The manager reads the manifest and removes each recorded file only if its size
and FNV-1a checksum still match. If a file was changed locally, it is kept and
the manifest is preserved so the operation can be completed deliberately:

```sh
sudo xenus-installer uninstall --force
```

Unknown files in `/usr/share/xenus` are never deleted. Directories are removed
only when empty. User configuration, data and cache directories are outside the
manifest and are never touched.

If there is no manifest, uninstall refuses instead of guessing paths. This
prevents a mistyped prefix from deleting unrelated files.

## Ubuntu and Fedora ARM64 PRoot

- Build natively; there are no architecture-specific flags.
- Run installation as root inside the PRoot container. If `sudo` is available,
  use it; otherwise run `make install` as the container root.
- No `systemctl`, `ldconfig`, AppArmor or SELinux helper is invoked. The
  binaries depend only on the normal runtime libraries already used by the
  desktop (`libX11`, `libcrypt`, `libc`).
- `DESTDIR` staging works without root for package or image preparation.
- `/usr/bin` is in the standard `PATH` for both distributions. The installer
  prints a warning if the chosen `BINDIR` is not on the current `PATH`.

## Installation tests

```sh
make test-install
```

The staged suite checks the `/usr/bin/xenus` layout, executable and resource
modes, manifest creation, idempotent reinstall, stale-symlink repair, alternate
prefixes, user-config preservation, safe uninstall of modified files, forced
uninstall and refusal without a manifest. It never writes to the real `/usr`.
