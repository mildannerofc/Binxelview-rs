# Binxelview (Rust)

[![Build](https://github.com/OWNER/binxelview-rs/actions/workflows/build.yml/badge.svg)](https://github.com/OWNER/binxelview-rs/actions/workflows/build.yml)

A Rust rewrite of [**Binxelview**](https://github.com/bbbradsmith/binxelview), Brad Smith's binary image
explorer: it shows the data of any file as a grid of pixels so you can find uncompressed graphics, tile maps,
palettes and other grid-organised data while reverse engineering unknown formats.

* **Same results as the original** – the pixel-extraction, stride, tiling, twiddle and palette algorithms are a
  direct port, and the 31 bundled `.bxp` presets are the **unmodified originals**. Preset files, options (`.ini`)
  files, command line options and palette formats (RGB24, VGA 6-bit, Microsoft RIFF, indexed images) are all
  compatible.
* **Modern UI** ([egui](https://github.com/emilk/egui)) with **light, dark and system themes**
  (*Options → Theme*), GPU accelerated, native file dialogs, drag & drop to open files.
* **Cross-platform**: Windows, Linux and macOS, on x64 and ARM64 (plus Windows x86).

Original project: <https://github.com/bbbradsmith/binxelview> · full original manual: [`docs/original-readme.txt`](docs/original-readme.txt)

## Download

Grab the build for your system from the [Releases](../../releases) page (or from the *Actions* artifacts of any commit):

| System | Files |
| --- | --- |
| Windows | `binxelview-<version>-windows-{x64,x86,arm64}.zip` (portable, includes presets) |
| Linux | `binxelview_<version>_{amd64,arm64}.deb`, `Binxelview-<version>-{x86_64,aarch64}.AppImage`, `binxelview-<version>-linux-{x86_64,aarch64}.tar.gz` |
| macOS | `Binxelview-<version>-macos-universal.dmg`, or `…-macos-arm64.zip` / `…-macos-x64.zip` |

Notes:

* **macOS**: the app is ad-hoc signed, not notarised. On first launch use *right click → Open*, or run
  `xattr -dr com.apple.quarantine Binxelview.app`.
* **Linux**: the AppImage needs `chmod +x` and a working OpenGL/Vulkan driver. File dialogs use the desktop
  portal (`xdg-desktop-portal`), present on practically all desktop environments; without it you can still open
  files by drag & drop or on the command line.
* 32-bit x86 builds exist only for Windows (macOS no longer runs 32-bit apps and the Linux GPU stack is not
  available for 32-bit on CI runners).

## Basic use

1. Open a binary file (`Ctrl+O`, drag & drop, or pass it on the command line).
2. Pick a preset from the **Preset** menu.
3. Scroll through the file and fine-tune the packing parameters until the grid of data lines up.
4. Hover over the image to see the position and value of each pixel; right click for *Save Image*,
   *Save All Visible*, *Position to Pixel* and *Pixels to Palette*.

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` / `Ctrl+R` | Open / reload file |
| `Ctrl+W` | Toggle the separate *Pixel Window* |
| `Alt+0` | Back to the start of the file |
| `Alt+B` `Alt+I` `Alt+X` `Alt+R` `Alt+N` | Advance by 1 byte / bit / pixel / row / image (add `Shift` to go backwards) |

The *Byte / Bit / Pixel / Row / Next* buttons also retreat with a right click or `Shift` + click.
The mouse wheel over the image scrolls the file.

### Command line and INI

All options of the original are supported (`-ini=`, `-saveini=`, `-preset=`, `-presetfile=`, `-presetdir=`,
`-pal=`, `-paltype=`, `-autopal=`, `-background=`, `-zoom=`, `-grid=`, `-hexpos=`, `-snapscroll=`,
`-splitview=`, `-splitvieww=`, `-splitviewh=`, `-horizontal=`) – see
[`docs/original-readme.txt`](docs/original-readme.txt). New in this version:

```
-theme=system|light|dark      (also saved in the INI file)
```

The INI file is searched in the current directory, next to the executable and in the user's local data
folder (`%LOCALAPPDATA%\Binxelview`, `~/.local/share/Binxelview`, `~/Library/Application Support/Binxelview`).

Presets are read from the folder next to the executable (`presets/`), from `/usr/share/binxelview/presets`
(DEB/AppImage) or `Contents/Resources/presets` (macOS app), or from any folder chosen with
*Preset → Set Directory…*.

## Building from source

```sh
cargo build --release          # needs Rust 1.95 or newer
cargo test                     # unit/integration tests (no GPU needed)
./target/release/binxelview [file]
```

Linux build dependencies: `pkg-config libxkbcommon-dev libwayland-dev libx11-dev libfontconfig1-dev`.

Packaging (the CI workflow does all of this automatically):

```sh
cargo install cargo-deb && cargo deb --no-build            # .deb
packaging/linux/build-appimage.sh 1.6.6 x86_64 dist        # AppImage
packaging/macos/build-app.sh 1.6.6 target/release/binxelview dist   # Binxelview.app
```

### Releasing

Push a tag such as `v1.6.7` (keeping `version` in `Cargo.toml` in sync): the **Build** workflow builds every
target, creates the DEB/AppImage/DMG/ZIP packages, and publishes them with a `SHA256SUMS.txt` on a GitHub
Release.

## Project layout

```
src/core/preset.rs    .bxp preset format (v1-v3)
src/core/render.rs    bit gathering, strides, tiling, twiddle, grid rendering, indexed export
src/core/palette.rs   automatic palettes (RGB, random, greyscale, cubehelix) and palette file formats
src/core/model.rs     application state: options/INI/CLI, presets, position/scroll, hit-testing, exports
src/app.rs            egui user interface (themes, panels, menus, pixel view, dialogs)
presets/              original presets (unchanged)
packaging/            .desktop, AppImage, macOS bundle
tests/core.rs         tests
```

The GUI-free `core` library is what guarantees compatibility; it is covered by tests, and the pixel extraction and
grid rendering were additionally cross-checked pixel by pixel against an independent transcription of the original
C# algorithm over every bundled preset, with horizontal/vertical layouts, both twiddle orders and negative or
out-of-range offsets.

## Differences from the C# original

* New UI (egui); controls are numeric drag-fields and a collapsible *Bit order* table.
* Light/dark/system theme. The default background colour for “no data” pixels follows the theme
  (`#F0F0F0` light, `#2B2B2B` dark) unless you choose one; pick *Auto* to return to the theme colour.
* Files larger than 2 GB can be opened (positions are still limited to the 32-bit range of the original controls).
* *Preset → Set Directory…* uses a real folder picker.
* The palette file format is chosen with a drop-down next to *Load…* (Auto = by extension) instead of the file
  dialog filter.
* Preset names are sorted case-insensitively.
* A preset with BPP 0 (invalid in the original UI) is raised to 1 instead of crashing.

## License

Creative Commons Attribution 4.0 – see [`LICENSE.md`](LICENSE.md). Original program © Brad Smith et al.
