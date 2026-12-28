# Packaging

Two ways to install Kritzl on Linux besides the download:

| | Pen path | Where |
|---|---|---|
| **AUR** (`kritzl`, `kritzl-git`) | Native, with the udev rule: the shortest pen path | `packaging/arch/` |
| **Flathub** (`org.kritzl.Kritzl`) | Sandboxed: the pen comes through the compositor, a bit slower | `packaging/flatpak/` |

The settings show a hint in Flatpak (Settings › Schreiben und Radieren › Anzeige) that the AUR build writes faster.
The detection is `run_in_flatpak()` in `kritzl-desktop/src/settings_ui.rs` (looked up once, no cost per frame).

Both share `kritzl-desktop/linux/org.kritzl.Kritzl.desktop` (`@BIN@` is replaced) and
`kritzl-desktop/linux/org.kritzl.Kritzl.metainfo.xml`. **With every release** add a `<release>` there next to the
`CHANGELOG.md` section, bump `pkgver` in `packaging/arch/kritzl/PKGBUILD` and `tag`/`commit`/`KRITZL_VERSION` in the
Flatpak manifest.

## AUR

```bash
cd packaging/arch/kritzl && makepkg -si        # release (needs the tag vX.Y.Z on GitHub)
cd packaging/arch/kritzl-git && makepkg -si    # builds `dev`
```

Publish: create the packages on aur.archlinux.org (account and SSH key are yours), push the PKGBUILD and
`makepkg --printsrcinfo > .SRCINFO` to `ssh://aur@aur.archlinux.org/kritzl.git`. Fill in the `Maintainer:` line first.
The package installs `70-kritzl-stift.rules` to `/usr/lib/udev/rules.d/`; the pacman hook of systemd reloads udev.
The rule matches only the Wacom WCOM4A00 (056A:4A00), like the direct reader. Without it, Kritzl uses the compositor path.

## Flatpak / Flathub

Needs `flatpak-builder` and the SDK extension:

```bash
flatpak install flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08 org.freedesktop.Sdk.Extension.rust-stable//26.08
```

1. `cargo-sources.json` (offline crates, already generated for the current `Cargo.lock`; regenerate after every dependency change, Flathub builds without network) from the tool in
   <https://github.com/flatpak/flatpak-builder-tools> (`cargo/flatpak-cargo-generator.py`):
   `python3 flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json`
2. Fill in `commit:` in the manifest (`git rev-parse v0.6.0^{commit}`).
3. `cd packaging/flatpak && flatpak-builder --user --install --force-clean build-dir kritzl.yml`
   (before the tag exists, test with a copy of the manifest whose source is `type: git`, `path: ../..`, `branch: dev`;
   built offline and started in the sandbox on 2026-12-13)
4. `flatpak run org.kritzl.Kritzl`, then check: file dialog, saving, pen input, the hint in the settings.
5. Lint: `flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest kritzl.yml` and
   `appstreamcli validate --pedantic --no-net kritzl-desktop/linux/org.kritzl.Kritzl.metainfo.xml`.
6. Submit: pull request to <https://github.com/flathub/flathub> (branch `new-pr`) with the manifest and
   `cargo-sources.json`, see <https://docs.flathub.org/docs/for-app-authors/submission>.

Open points for Flathub:
- **App ID.** `org.kritzl.Kritzl` comes from the domain `kritzl.org`; Flathub verifies it with a token file under
  `https://kritzl.org/.well-known/org.flathub.VerifiedApps.txt`. The same ID is used everywhere on Linux (window app ID,
  `.desktop` file, icon, AppStream). `kritzl.yml` has to be called `org.kritzl.Kritzl.yml` in the Flathub pull request,
  and `kritzl-start.sh` and `cargo-sources.json` go with it.
- **Git storage.** The runtime has no `git`, so the manifest builds it. Over SSH it uses the user's SSH agent and
  `known_hosts`; key files, `~/.gitconfig` and HTTPS credential helpers are not visible in the sandbox.
- **Screenshots** in the metainfo point to `docs/media/` at the release tag; move the tag in the URL with every release.
- **Permissions.** Every entry in `finish-args` needs a short reason in the pull request.
- **Runtime.** Flathub wants the latest runtime at the time of submission (26.08 when this was written).
