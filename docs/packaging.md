# Packaging DiagCraft

Release artifacts go to `dist/` (git-ignored). `<version>` is the `[workspace.package]` version in
the root `Cargo.toml`; it is also the version resource of `diagcraft.exe` (Explorer's Details tab).

| Artifact | Built by |
| --- | --- |
| `diagcraft-<version>-win64-setup.exe` | `packaging/windows/package.ps1` (Inno Setup) |
| `diagcraft-<version>-win64-portable.zip` | `packaging/windows/package.ps1` |
| `DiagCraft-<version>-x86_64.AppImage` | `packaging/linux/package.sh` (Debian 13) |

Every package holds the app, `diagcraft-cli`, `libs/` without `libs/_src` (the generator sources),
`scripts/`, `docs/manual/`, the README and the licence files. The app looks for `libs` and `scripts`
next to its executable, then in `../share/diagcraft` (the Linux layout), then in the source tree
(developer builds).

## Windows

Needs the Rust toolchain and Inno Setup 6.3 or later (`winget install JRSoftware.InnoSetup`).

```powershell
powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
#   -SkipBuild     reuse target\release
#   -NoZip -NoInstaller
#   -Iscc <path>   ISCC.exe when it is not found
```

The script builds both executables in release, stages them in `dist\stage\diagcraft`, checks the
staged libraries with `diagcraft-cli ldlib validate`, zips the stage and compiles
`packaging\windows\diagcraft.iss`.

The installer:

- installs for all users in `Program Files\DiagCraft` (it asks for elevation);
- registers `.diagcraft` as a DiagCraft drawing (a task, on by default) and adds DiagCraft to
  "Open with" for `.vsdx`, `.vsdm`, `.vstx` and `.ldgt` without taking them over;
- adds `diagcraft` to App Paths (Win+R, `start diagcraft`) and a Start menu entry;
- speaks English and Italian;
- leaves settings, user libraries, user scripts and the API key in place on uninstall.

`diagcraft.exe` is a GUI-subsystem program in release builds; use `diagcraft-cli.exe` from
terminals and as the MCP server command.

## Linux (AppImage)

On Debian 13 (trixie) x86_64, or in WSL on Windows:

```sh
packaging/linux/package.sh --deps     # first time: apt packages and rustup
packaging/linux/package.sh            # later runs
#   --work DIR   build area on a Linux file system (default ~/diagcraft-appimage)
#   --dist DIR   where the AppImage goes (default <src>/dist)
```

From Windows: `wsl -d <debian distro> -- bash /mnt/d/<path>/packaging/linux/package.sh --deps`.
The source is copied to the work area, because building on `/mnt/<drive>` is slow; its `target`
is kept between runs.

The AppDir follows the usual layout: `usr/bin/{diagcraft,diagcraft-cli}`,
`usr/share/diagcraft/{libs,scripts,docs}`, the desktop file, the MIME type for `.diagcraft` and
`.ldgt` (`packaging/linux/diagcraft-mime.xml`), the AppStream metainfo and the hicolor icons.
`linuxdeploy` bundles the shared libraries; FUSE is not needed to build (it runs with
`APPIMAGE_EXTRACT_AND_RUN=1`). The script ends with a smoke test: the bundled libraries validate
and a Rhai script finds symbols.

## Icons

`packaging/icons/make_icons.py` (Pillow) writes `diagcraft.svg`, `diagcraft.ico` (16–256 px) and
`diagcraft-<size>.png`. The 256 px PNG is also the window icon (`apps/diagcraft/src/main.rs`).

## Translations

The interface catalogs are `apps/diagcraft/i18n/<locale>/diagcraft.tsv` (craft-i18n format:
`context⇥English⇥translation`). They are embedded at build time. A test checks that every string
the code looks up (`tr("…")`, `trf("…")`) and every command label has an Italian row. When
`CRAFT_I18N_DIR` names a checkout of the craft-i18n catalogs, their shared rows (the Craft
widgets' own words) are embedded too.
