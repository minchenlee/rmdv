---
title: Install
description: Install, update and remove rmdv on macOS, Windows and Linux.
---

rmdv is one program with no account and nothing to set up. Pick your system below.

## macOS

Download the disk image for your Mac from [Releases](https://github.com/minchenlee/rmdv/releases/latest) and drag rmdv to Applications:

- Apple silicon: `rmdv_*_aarch64.dmg`
- Intel: `rmdv_*_x86_64.dmg`

The app is signed and notarized.

To install from a terminal instead, use the script. It also sets up the `rmdv` command.

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh
```

The script installs the latest release for your account without `sudo`. It checks the download against the checksums of the release before it replaces anything. You can [read the script](https://github.com/minchenlee/rmdv/blob/main/scripts/install.sh) first.

## Windows

Download one of these from [Releases](https://github.com/minchenlee/rmdv/releases/latest):

- `rmdv_*_x64-setup.exe` installs rmdv.
- `rmdv.exe` runs without installing.

They are not code-signed, so SmartScreen may ask you to confirm. To read PDF files, use the installer: it also installs `pdfium.dll`, which the single `rmdv.exe` comes without.

## Linux

rmdv runs on x86-64, on Ubuntu 22.04 and later or a system of about the same age. The script from the macOS section works here too. It adds rmdv to your application menu.

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh
```

To do it by hand, download `rmdv-*-x86_64.AppImage`, make it executable, and run it:

```sh
chmod +x rmdv-*-x86_64.AppImage
./rmdv-*-x86_64.AppImage
```

## The rmdv command

The install script sets up the `rmdv` command for you. If you installed the app by hand on macOS or Linux, open it once, press <kbd>⌘⇧P</kbd>, and run **Install CLI**. The command goes to `/usr/local/bin/rmdv` on macOS and `~/.local/bin/rmdv` on Linux.

If your terminal cannot find `rmdv`, add that folder to your `PATH`. [Command line and agents](cli.md) lists what the command can do.

## Build from source

You need Rust 1.95 or newer.

```sh
git clone https://github.com/minchenlee/rmdv && cd rmdv
cargo build --release
./target/release/rmdv path/to/file.md
```

The build downloads the PDFium library to read PDF files. To leave it out, add `--no-default-features`.

## Updates

rmdv looks for a new version when it starts and every six hours after that. To look now, run **Check for Updates** from the command palette (<kbd>⌘⇧P</kbd>).

On macOS and Linux, rmdv downloads the update, checks it, and asks before it installs. On Windows it tells you about the new version and links to the installer. If you used the script, you can also run it again to update.

The [changelog](https://rmdv.mclee.dev/changelog/) says what each version brings.

rmdv does not look for updates while [offline mode](cli.md#offline-mode) is on.

## Uninstall

If you used the script, run it with `--uninstall`:

```sh
curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh -s -- --uninstall
```

Otherwise delete the app. On Windows, use the uninstaller in the system settings. Your notes and rmdv's settings stay either way. [Where rmdv keeps its files](troubleshooting.md#where-rmdv-keeps-its-files) lists the folders to delete if you want those gone too.
