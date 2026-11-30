<div align="center">

[<img src="https://raw.githubusercontent.com/hydralauncher/hydra/refs/heads/main/resources/icon.png" width="144"/>](https://help.hydralauncher.gg)

  <h1 align="center">Hydra Launcher</h1>

  <p align="center">
    <strong>Hydra Launcher is an open-source gaming platform created to be the single tool that you need in order to manage your gaming library, from PC games to the classics. Hydra is written in Node.js (Electron, React, Typescript) and Rust, with libtorrent providing the torrent engine.</strong>
  </p>

> **🍎 macOS fork.** This repository is a macOS-focused fork of
> [hydralauncher/hydra](https://github.com/hydralauncher/hydra). It adds Windows
> games via Steam Play / NotProton, CrossOver &amp; Bottles detection, Wine-prefix
> cloud saves, and real macOS application shortcuts — while staying mergeable
> with upstream. Prebuilt macOS releases are on the
> [releases page](https://github.com/cometmcisaac/hydra-macos/releases); see
> **[docs/macos.md](./docs/macos.md)** for everything else.

[![build](https://img.shields.io/github/actions/workflow/status/hydralauncher/hydra/build.yml)](https://github.com/hydralauncher/hydra/actions)
[![release](https://img.shields.io/github/package-json/v/hydralauncher/hydra)](https://github.com/hydralauncher/hydra/releases)
[![chocolatey](https://img.shields.io/chocolatey/v/hydralauncher.svg)](https://community.chocolatey.org/packages/hydralauncher)
[![aur](https://img.shields.io/aur/version/hydra-launcher-bin)](https://aur.archlinux.org/packages/hydra-launcher-bin)

![Hydra Launcher Home Page](./docs/screenshot.png)

</div>

## Features

### Library

- Add games you own, or any executable as a custom game, and organize them with collections, favorites and pins
- Import your Steam library, playtime and achievements by connecting your Steam account
- Link your Epic Games account to import, install and launch your Epic library
- Scan your drives for games that are already installed
- Track playtime for everything you launch through Hydra
- Customize covers, heroes, logos and icons, or pick artwork from SteamGridDB
- Create desktop and Steam shortcuts for any game

### Catalogue

- Navigate through a rich catalogue with a powerful suggestion algorithm
- Discover new games that you haven't played before
- Read and write reviews, unlocked once you have played a game for a while
- See ProtonDB ratings on Linux before you install

### Downloads

- Built-in download manager with a queue, pause and resume, seeding control and automatic extraction
- Debrid service support for faster downloads

### Hydra Classics

- Point Hydra at your ROM folders and get a matched library with covers, metadata and one-click play
- Works with DuckStation, PCSX2, RPCS3, shadPS4, PPSSPP, Dolphin and RetroArch, and can find or install them for you
- Recomps: install community recompiled classics that run natively on PC, then point Hydra to your ROM and play

### Achievements

- Unlock achievements with in-game notifications and a custom unlock sound
- Steam and Epic achievements merged into a single list per game
- RetroAchievements integration for classic games, plus trophy tracking in RPCS3 and shadPS4

### Hydra Cloud

- Save your game progress in the cloud, with automatic sync and conflict resolution
- Cloud saves for emulator games, memory cards included
- Save your achievements on the cloud, then show and compare them with other users
- Souvenirs: a screenshot saved at the moment an achievement unlocks
- Animated profile pictures and banners

### Social

- Have a nice profile that shows what you are playing to your friends, with visibility controls
- Add friends by friend code and chat with them without leaving the launcher
- Capture screenshots with a hotkey or your gamepad, then share them on your profile
- Climb the leaderboards for playtime, achievements, sessions and more

### Everything else

- Big Picture mode for controller-first play on the TV or a handheld
- Decky Loader plugin for Steam Deck
- Run Windows games on Linux through Proton and UMU, with per-game Proton versions, Wine prefixes, Winetricks, GameMode and MangoHud
- Custom themes with a built-in editor and a theme store
- Available in more than 30 languages

## macOS (this fork)

Upstream Hydra targets Windows and Linux. This fork adds macOS support:

- **Windows games on macOS** — `.exe` games launch through Steam Play +
  [NotProton](https://github.com/notproton) as managed non-Steam shortcuts.
- **CrossOver & Bottles** — Hydra detects the bottle containing a game (or uses
  the Wine prefix you pick) and launches it there.
- **Cloud saves in Wine prefixes** — Windows-game saves sync from inside the
  Wine prefix; native macOS games keep normal save locations.
- **Application shortcuts** — "Create shortcut" writes a real `.app` bundle to
  `/Applications` that relaunches the game through Hydra.
- **Update notifications** — the app tells you when a newer release of this fork
  is available and links to the download page (unsigned macOS builds can't
  self-install).

Full details, build instructions, and the upstream-sync procedure live in
**[docs/macos.md](./docs/macos.md)**.

### Download / quick start (macOS)

Grab the latest DMG for your Mac from the
[releases page](https://github.com/cometmcisaac/hydra-macos/releases) (arm64 for
Apple Silicon, x64 for Intel). Releases are unsigned; after copying to
`/Applications` run `xattr -cr /Applications/Hydra.app` before opening.

Or build it yourself:

```sh
yarn install
yarn build:mac          # -> dist/Hydra-<version>.dmg
```

### Keeping the fork up to date

`main` mirrors `upstream/main`; the macOS work lives on `macos-native`. Pull
upstream updates with a merge:

```sh
git fetch upstream
git checkout macos-native && git merge upstream/main
```

## Build from source and contributing

Please, refer to our Documentation pages: [docs.hydralauncher.gg](https://docs.hydralauncher.gg/knowledge)

Official builds are published for Windows and Linux only. There are no official macOS builds for now.

### Local development requirements

- Node.js + Yarn
- Rust toolchain (for `hydra-native`)
- Git and a C++ toolchain (Visual Studio C++ Build Tools on Windows, GCC/Clang on Linux). The native build obtains CMake and CTest automatically through vcpkg.

After installing dependencies, `postinstall` builds the Rust native addon automatically (`hydra-native/hydra-native.node`).

The native build includes a Rust wrapper around pinned libtorrent. Development and packaged torrenting no longer require Python.

On Windows x64 and Linux x64, the libtorrent bridge comes prebuilt from `native/torrent-bridge/prebuilt`, so installs skip compiling libtorrent through vcpkg. Other platforms build it from source. When a branch push changes `native/torrent-bridge` or `scripts/build-torrent-bridge.cjs`, the "Torrent bridge prebuilts" workflow rebuilds the binaries and commits them to that branch; until then, installs build the bridge from source. Set `HYDRA_TORRENT_BRIDGE_FROM_SOURCE=1` to always build it from source.

## Contributors

<a href="https://github.com/hydralauncher/hydra/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=hydralauncher/hydra" />
</a>

## License

Hydra is licensed under the [MIT License](LICENSE).
