<div align="center">

# RustyZoo

**A fan-made, open-source remake of the Zoo Tycoon (2001) engine, written in Rust.**

[![CI](https://github.com/RustyZoo/RustyZoo/actions/workflows/ci.yml/badge.svg)](https://github.com/RustyZoo/RustyZoo/actions/workflows/ci.yml)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)

[Screenshots](https://github.com/RustyZoo/screenshots) · [Roadmap](https://github.com/RustyZoo/RustyZoo/milestones) · [Project board](https://github.com/orgs/RustyZoo/projects/1) · [Usage](docs/usage.md)

</div>

RustyZoo is a standalone program that plays the original game from the data of your own copy, the way [OpenRCT2](https://openrct2.io/) does for RollerCoaster Tycoon.

We love this game and want it to keep running on today's computers, unchanged: same rules, same look, same animals with the same moods.

> [!IMPORTANT]
> RustyZoo contains no part of the original game: no code, no pictures, no sounds, no text. You need your own copy of the game (see [below](#you-need-the-game)). RustyZoo is not affiliated with or endorsed by Microsoft or Blue Fang Games.

## Where we are

You can play the whole game: freeform zoos, tutorials and scenarios, up to the win. What is left are [small differences](https://github.com/RustyZoo/RustyZoo/issues?q=is%3Aopen+label%3Aparity-edge) with the original, and what we add to it.

| | Feature |
| :---: | --- |
| ✅ | Freeform maps, tutorials, scenarios, research, awards and saved games |
| ✅ | The game in the language of your copy (Chinese, Japanese and Korean letters [do not show yet](https://github.com/RustyZoo/RustyZoo/issues/1279)) |
| ✅ | [Ready-to-run downloads](https://github.com/RustyZoo/RustyZoo/releases/latest) for Windows, macOS and Linux |
| ✅ | Mods made by fans, added from the launcher |
| 🚧 | The [web](docs/web.md) version, which you can [play now](https://rustyzoo.com/play/), and the [iPad and iPhone](docs/ios.md) version |
| 🚧 | The Enhanced version: wide screens, gamepad, autosaves, faster game speeds, streaming with your viewers |
| 🔜 | [Multiplayer](https://github.com/RustyZoo/RustyZoo/issues/447) and [Android](https://github.com/RustyZoo/RustyZoo/issues/253) |

Each step is compared with the original, picture by picture, in the [screenshots repository](https://github.com/RustyZoo/screenshots).

## You need the game

| Option | Where |
| --- | --- |
| The full game | Zoo Tycoon: Complete Collection |
| The free trials | Still hosted by Microsoft: [Zoo Tycoon](https://download.microsoft.com/download/zootycoon/Trial/2.0/W9X2KMeXP/EN-US/ZooTycoon.exe) and [Marine Mania](https://download.microsoft.com/download/zootycoon/Trial/1.0b/WIN98XP/EN-US/mardinotrial.exe) |

> [!TIP]
> The launcher downloads either trial for you when no game is found, and unpacks it once you accept its license. `ci/fetch-trials.sh <dir>` does the same for both trials from a terminal (it needs [7-Zip](https://www.7-zip.org/)).

## Building

You need [Rust](https://rustup.rs/) (the version in `rust-toolchain.toml` is installed for you), CMake and a C compiler. SDL3 is built from source, nothing else to install.

On Windows use the Visual Studio build tools (MSVC); on macOS, the Xcode command line tools.

```sh
cargo build --release
```

Dev builds (`cargo build`) keep only line tables, so panics still show file and line, and write less to disk.

An early web build runs the game in a browser on your own files (no game files in the page; each release ships it, played at https://rustyzoo.com/play/): see [docs/web.md](docs/web.md). An early iPad and iPhone build (one app, landscape), for the simulator or (signed by you) a device, is described in [docs/ios.md](docs/ios.md).

> [!NOTE]
> On Linux, install SDL's development packages first if you want a real window and sound: the list is in [docs/usage.md](docs/usage.md#linux-packages).

## Playing

Open RustyZoo (a double-click, or `rustyzoo` with no arguments) to start at the main menu. It looks for your game in the usual install places (CD, Complete Collection, Steam, GOG, Wine and Proton prefixes). A small launcher window shows at every start (until you clear its "Show this window at start" box). It shows the game folder (Browse picks another, the one with `zoo.ini`, and it is remembered; without a game, two buttons download a limited free trial, show its license for you to accept, and use it; a trial folder is said to be one, with a hint to Browse to the full game) lets you choose Original or Enhanced (the improved rules profile: it fills wide screens, plays with a gamepad or a Steam Deck, autosaves every month and adds optional improvements), and asks whether to send anonymous start statistics and crash reports (only the questions this build asks: none without a server in the build or with `RUSTYZOO_NO_CRASH_REPORTS` set, and then, with its box cleared, the launcher shows only when the game is not found); Play starts the game. A "Streamer mode" box hides the game folder, your user name and the paths of your files in the launcher, the message line of a snapshot and the error texts, for a stream or a video. To change those answers or show the window again, start with `rustyzoo --setup` (or hold Shift at a start with no arguments, on Windows and macOS) to reopen the launcher, or use the "RustyZoo Settings" entry added under Exit in the main menu and under Exit Game in the options window, where it reads "RustyZoo" (in a game it asks whether to save first, then ends the game and shows the launcher with Cancel, which goes back to the main menu as before, and Restart, which keeps the changes and starts again; the trial buttons show there too, to switch folders). An official build also checks for a newer version at the start (the "Check for updates" box in the launcher turns it off) and offers Install, Later or Skip this version (an install that cannot update itself, such as the Flatpak or an App Store build, opens the download page or the App Store instead of Install), after showing what changed in every version newer than yours (in French when your game is, else English). The launcher's Changelog button lists the changes of every version. Its Mods button opens the page of the mods (add, remove, order, on and off, and a mark on a mod that has a problem, with what to do). Its Settings button opens a page for the Enhanced version, with no file to edit: how often the game saves by itself, the button and text size, the gamepad, and streaming (bots, viewers, the votes of the chat on what happens in the zoo, and buttons that copy the address for OBS and the key for bots); each change there is saved at once. On macOS the menu bar also has a Help menu (the website) and, in an official build, "Check for Updates..." under the application menu. The launcher's own words are in French when your game is (else, without a game, when your system is), and English otherwise; its buttons light up under the pointer and show pressed when clicked. A gamepad works it too: the D-pad or the left stick moves a focus ring, A acts, B goes back, Start plays; so does a keyboard, with the arrows, Return and Escape. You can also point it at the folder, or set `ZT_DATA_DIR` once:

```sh
rustyzoo --data "/path/to/Zoo Tycoon" run                     # start at the main menu
rustyzoo --data "/path/to/Zoo Tycoon" run maps/default.zoo    # open one map directly
```

RustyZoo never writes into your game folder. Your settings and saved games go to a folder of your own:

| System | Settings | Saved games |
| --- | --- | --- |
| Linux | `~/.config/RustyZoo` | `~/.local/share/RustyZoo/Saved Games` |
| Windows | `%APPDATA%\RustyZoo` | `%APPDATA%\RustyZoo\Saved Games` |
| macOS | `~/Library/Application Support/RustyZoo` | `~/Library/Application Support/RustyZoo/Saved Games` |

Every command, option and test tool is described in [docs/usage.md](docs/usage.md).

To make a mod, start with [docs/modding.md](docs/modding.md): it goes from an empty folder to an object that can be bought in the game.

## Similar projects

Other people are bringing Zoo Tycoon back too. Have a look:

| Project | Language | What it is |
| --- | --- | --- |
| [AlexC1991/zt1-engine](https://github.com/AlexC1991/zt1-engine) | C++ | Our sister project: a C++ engine for Windows with a playable weekly alpha. Same goal as RustyZoo, a different approach. Grown from Wouter Wijsman's zt1-engine, and the first project to mention RustyZoo, thank you! 💚 |
| [sharkwouter/zt1-engine](https://github.com/sharkwouter/zt1-engine) | C++ | The original zt1-engine |
| [OpenZT](https://github.com/openzt1/openzt) | Rust | A work-in-progress project that runs inside the original game to fix and extend it |

Made something Zoo Tycoon related? [Open an issue](https://github.com/RustyZoo/RustyZoo/issues/new) and we will add it.

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [architecture notes](docs/architecture.md).

## Licences

RustyZoo is free software under the [GNU General Public License, version 3 or later](LICENSE), with an [additional permission](LICENSE-EXCEPTION) (GPL section 7) that allows conveying it through app stores, such as the Mac App Store, whose terms restrict recipients; the source stays available under the GPL. It includes two other free works, each under its own licence:

| Part | Licence |
| --- | --- |
| Liberation Sans fonts in `fonts/` | SIL Open Font License 1.1 (`fonts/OFL.txt`) |
| Indeo 5 video decoder of [NihAV](https://nihav.org) by Kostya Shishkov, trimmed, in `vendor/nihav` (plays the intro movies) | AGPL-3.0-or-later (`vendor/README.md`) |

The release packages also carry `THIRD-PARTY-NOTICES.txt`, the licence texts and copyright notices of the Rust crates compiled into the program (generated with [cargo-about](https://github.com/EmbarkStudios/cargo-about) from `Cargo.lock`).

This software is based in part on the work of the Independent JPEG Group (the DCT code of the `jpeg-encoder` crate, which writes the snapshots).
