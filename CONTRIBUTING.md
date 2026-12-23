# Contributing

Thank you for helping! / ¡Gracias por ayudar! Issues and pull requests are welcome in English or Spanish.

## Report a problem

[Open an issue](https://github.com/AstroSoftwareMoon/AstroFiles/issues/new/choose) and say what you did, what happened and what you expected. If the program doesn't start, add the file `%TEMP%\AstroFiles-error.log` if it exists.

## Improve a translation

Each language is one file in [`locales/`](locales), such as `locales/fr.json`. Edit the text on the right of each line, keep `{}` where it is, and send a pull request. The tests check that no text is missing.

To add a language, copy `locales/en.json`, translate it, and add one line to the list in [`src/i18n.rs`](src/i18n.rs). Right-to-left languages don't display well yet.

## Change the code

```sh
cargo run                                   # start it
cargo test                                  # run the tests
cargo clippy --all-targets -- -D warnings   # find mistakes
cargo fmt                                   # format the code
```

It also runs on Linux for development, with a simple stand-in for what only Windows has. The CI builds it on Windows, uses it there with the keyboard, and keeps the program and some screenshots as artifacts.

| File | What it does |
| --- | --- |
| `src/model.rs` | Reads and sorts folders |
| `src/ops.rs` | Copy, move, delete, rename, undo |
| `src/search.rs` | The search language |
| `src/analyze.rs` | Disk usage, duplicates, checksums and folder sizes |
| `src/preview.rs` | Thumbnails and previews |
| `src/archive.rs` | ZIP, 7z and TAR files |
| `src/compare.rs` | What differs between two folders |
| `src/index.rs` | The names that "go to" searches |
| `src/images.rs` | Converting pictures |
| `src/platform.rs` | Drives, the clipboard, opening files |
| `src/shell.rs` | Thumbnails, the menu and dragging, through Windows |
| `src/setup.rs` | Installing and removing the program |
| `src/ui/` | The window; `commands.rs` lists every command and shortcut |

After using a new icon in `src/ui`, run `tools/glyphs.py`, which keeps the icon font small.
