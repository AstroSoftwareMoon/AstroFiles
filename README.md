<div align="center">

<img src="assets/logo.svg" width="96" alt="">

# AstroFiles

**A free, fast and minimal file explorer for Windows 10 and 11, written in Rust.**

[![CI](https://github.com/AstroSoftwareMoon/AstroFiles/actions/workflows/ci.yml/badge.svg)](https://github.com/AstroSoftwareMoon/AstroFiles/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4.svg)

**English** · [Español](docs/README.es.md) · [Português](docs/README.pt-BR.md) · [Français](docs/README.fr.md) · [Deutsch](docs/README.de.md) · [Italiano](docs/README.it.md) · [Русский](docs/README.ru.md) · [日本語](docs/README.ja.md) · [한국어](docs/README.ko.md) · [简体中文](docs/README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/hero-dark.webp">
  <img src="docs/hero-light.webp" alt="A folder of photos in AstroFiles, with a preview on the right">
</picture>

</div>

It looks and works like the explorer you already know, and adds what's missing: two panes, a real search, batch renaming, disk usage, duplicates and undo. One small program, with no installer, no ads, no account and no telemetry.

## Features

- **Tabs and two panes.** Tabs come back when you reopen the program. <kbd>Ctrl</kbd>+<kbd>D</kbd> puts two folders side by side.
- **Fast.** Folders are read and sorted by several threads, and lists only draw what you see. [Numbers below](#speed).
- **Preview.** Pictures, text, code in color and the contents of ZIP files, without opening them.
- **Search that understands you.** `invoice ext:pdf size:>1mb modified:<30d` looks through every subfolder, and `content:` inside files.
- **Undo.** <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes back copies, moves, renames and new files.
- **Batch rename.** With patterns, find and replace, and the result shown before you accept.
- **Disk usage.** A map that shows what fills your drive.
- **Duplicates.** Finds identical files by content, and always leaves one copy.
- **ZIP.** Compress and extract, with progress.
- **Keyboard first.** <kbd>Ctrl</kbd>+<kbd>K</kbd> finds every command by name.
- **Light and dark.** It follows Windows, or picks its own theme and accent color.
- **Ten languages.** It starts in the language of your Windows.

| Two panes | Disk usage |
| --- | --- |
| ![Two folders side by side](docs/split.webp) | ![A map of the largest folders and files](docs/disk-usage.webp) |
| **Batch rename** | **Every command, one shortcut away** |
| ![Twelve songs about to be renamed](docs/batch-rename.webp) | ![The command palette](docs/palette.webp) |
| **List and text preview** | **In your language** |
| ![A list of documents](docs/list.webp) | ![The program in Japanese](docs/japanese.webp) |

<sub>The pictures come from the development build on Linux, which is why paths start with `/`. On Windows you see your drives and the Segoe UI font.</sub>

## Download

Get `AstroFiles.exe` from the [releases page](https://github.com/AstroSoftwareMoon/AstroFiles/releases) and open it. There is nothing to install. It needs 64-bit Windows 10 or 11.

> [!NOTE]
> The program isn't signed with a paid certificate, so Windows may show a SmartScreen warning the first time. Each release has a `SHA256SUMS.txt` to check the download, and you can always [build it yourself](#build-it).

## Search

Press <kbd>Ctrl</kbd>+<kbd>F</kbd> and combine as you like:

| Write | To find |
| --- | --- |
| `holiday 2026` | names with both words, ignoring accents and capitals |
| `*.tmp` | names that match a pattern |
| `ext:jpg,png` | these types |
| `size:>100mb` · `size:<1kb` | larger or smaller files |
| `modified:<7d` · `modified:>1y` | changed in the last week, or not for a year |
| `content:budget` | files with this text inside |

## Shortcuts

| | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | All commands |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | New tab · close · reopen |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> · <kbd>F6</kbd> | Two panes · go to the other one |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>→</kbd> · <kbd>←</kbd> | Copy · move to the other pane |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> · <kbd>Ctrl</kbd>+<kbd>F</kbd> | Type a path · search |
| <kbd>F2</kbd> | Rename one item or many |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> | Copy the path |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> · <kbd>Ctrl</kbd>+<kbd>2</kbd> | List · icons |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | Disk usage |
| <kbd>Alt</kbd>+<kbd>P</kbd> · <kbd>Ctrl</kbd>+<kbd>H</kbd> | Preview · hidden files |
| <kbd>F1</kbd> | The full list |

The ones you know from Windows work too: <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>X</kbd>, <kbd>V</kbd>, <kbd>Z</kbd>, <kbd>Delete</kbd>, <kbd>Alt</kbd>+<kbd>↑</kbd>…

## Speed

A folder with 100 000 files, on a 4-core 2.1 GHz virtual machine **with Linux**. Windows and its antivirus can be slower:

| | |
| --- | --- |
| Read the folder | 129 ms |
| Sort by name | 86 ms |
| Search for a name | 157 ms |

Try it with your own folders: `cargo run --release --example bench -- C:\Folder`

## Build it

With [Rust](https://rustup.rs) 1.92 or later:

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

The program is then in `target/release/AstroFiles.exe`. It also starts on Linux, but only to make development easier.

## What it can't do yet

- Dragging files **out** to other programs. Dragging them in, and between its own tabs and panes, works. So does copy and paste, both ways.
- Showing the extra right-click entries that other programs add to the Windows explorer.
- Phones and other devices without a drive letter.
- Right-to-left languages.

## Contribute

Ideas, bug reports and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). The translations were made by a machine, so corrections from native speakers help a lot. Each language is one file in [`locales/`](locales).

If AstroFiles is useful to you, a ⭐ helps other people find it.

## License

[MIT](LICENSE). Fonts, icons and libraries are listed in [THIRD-PARTY.md](THIRD-PARTY.md).
