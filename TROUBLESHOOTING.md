# Troubleshooting Respeek on Linux

Start here:

```bash
respeek --check
```

It checks the display, the data collector, the hardware-name database and your settings file, and
prints what is wrong. For a local build the program is `~/.local/lib/respeek/respeek`.

## Clicking Respeek in the menu does nothing

**Cause.** The menu entry points at a program that no longer exists. Linux desktops hide or ignore such
an entry without showing an error.

This is what happened on 2026-12-16. `scripts/install-local.sh` used to write a menu entry that pointed
straight into the checkout, at `target/release/respeek`. A disk cleaner (Sift's "purge", which removes
`target/` and `node_modules/` from projects that have not changed for a week) deleted that folder, and
the app with it. `cargo clean` has the same effect.

**Check.**

```bash
grep ^Exec= ~/.local/share/applications/io.respeek.Respeek.desktop
```

If the file named there is missing, this is the problem.

**Fix.** Build and install again (see below). `install-local.sh` now copies the program to
`~/.local/lib/respeek`, which `cargo clean` and project cleaners don't touch.

## Respeek vanishes when it is opened a second time

**Cause.** Up to 0.1.0, opening Respeek while it was running, or double-clicking its icon, crashed the
running copy with `a webview with label "main" already exists`. The second copy exited silently, so no
window was left.

**Fix.** Fixed after 0.1.0: a second launch now brings the open window forward.

## "Respeek could not start its data collector"

Respeek reads the system through a helper program, `respeek-magpie`, which sits next to `respeek`.

- **No such file or directory:** the helper is missing. Reinstall, or for a local build run
  `./scripts/build-magpie.sh` and build again.
- **Keeps stopping:** run the helper in a terminal to see its error. A missing library shows up in
  `ldd ~/.local/lib/respeek/respeek-magpie | grep "not found"`.
- **Does not respond:** something on the system is blocking it. `RUST_LOG=debug respeek` shows the last
  thing it tried to read.

## The window is blank

Try `WEBKIT_DISABLE_DMABUF_RENDERER=1 respeek`. This mostly affects NVIDIA-only Wayland setups. If the
interface has not loaded after 20 seconds, Respeek says so in the terminal.

## Settings were reset

If `~/.config/respeek/settings.toml` can't be read as valid TOML, Respeek starts with the defaults and
keeps the old file as `settings.toml.bad` in the same folder.

## Build and run from source

```bash
sudo apt install -y build-essential cmake pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev \
  librsvg2-dev libudev-dev libsystemd-dev libdbus-1-dev libgbm-dev libdrm-dev libxdo-dev

git submodule update --init --recursive
npm ci
./scripts/build-magpie.sh
npm run tauri -- build --no-bundle -- --locked
./scripts/install-local.sh
```

The Rust version is pinned in `rust-toolchain.toml`, the Node version in `.nvmrc`, and every dependency
in `Cargo.lock` and `package-lock.json`. Use `npm ci`, not `npm install`, to get exactly those versions.

To check that a build really opens:

```bash
./scripts/smoke-test.sh
```

To remove a local install:

```bash
rm -r ~/.local/lib/respeek ~/.local/share/applications/io.respeek.Respeek.desktop
```
