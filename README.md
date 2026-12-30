# Peekly — Fast Rust Image Viewer & Comic Reader for Windows, macOS, and Linux

> [!WARNING]
> Peekly is still in active early development and is not ready for general use. If you just need an image viewer, pick a mature one for now.

> A lightweight, cross-platform Honeyview alternative for browsing images and reading CBZ/CBR comics in memory, with archives opened straight from RAM and nothing unpacked to disk.

**Peekly** is a cross-platform desktop image viewer and comic book reader written in Rust. It brings the fast, distraction-free browsing feel of Honeyview — a lightweight Windows image viewer that is no longer maintained — to Windows, macOS, and Linux, with the same keyboard shortcuts and interaction logic on every platform.

Peekly opens modern image formats (HEIC, AVIF, JPEG XL, WebP, animated GIF/APNG, camera RAW), plays animated images frame by frame, and streams images straight out of ZIP, CBZ, CBR, 7z, RAR and many other archives. Background threads decode the next pages while you view the current one, and a bounded LRU cache keeps memory usage predictable for collections with thousands of high-resolution images. Rendering runs through the GPU-accelerated `eframe`/`egui` (glow) pipeline.

The scope is image viewing: browsing folders and archives, comic and manga reading, slideshows, bookmarks, and EXIF metadata inspection.

## Contents

- [Key features](#key-features)
- [Supported image formats](#supported-image-formats)
- [Supported archive formats](#supported-archive-formats)
- [Build from source](#build-from-source)
- [Usage and command-line options](#usage-and-command-line-options)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Configuration](#configuration)
- [Peekly compared with other image viewers](#peekly-compared-with-other-image-viewers)
- [Project status and documentation](#project-status-and-documentation)

## Key features

### Fast image viewing for large collections

- **Look-ahead decoding**: worker threads decode the next N pages in the background while the current image is on screen; stale requests are dropped when you jump around.
- **Bounded memory**: decoded pages live in an LRU pool with a configurable byte budget (`cache_memory_mb`, 512 MB by default), so browsing very high-resolution collections stays within a fixed ceiling.
- **GPU rendering**: `eframe`/`egui` with the glow backend uploads decoded pages as textures; zoom and pan stay responsive.
- **Fast archive access**: ZIP central directories are cached for the session, and a `look_ahead` window controls how much work is queued per navigation step.

### Read comic archives without extracting

- Open ZIP, ZIPX, CBZ, RAR, CBR, 7z, CB7, TAR, LZH/LHA, CAB, ALZ, EGG, ISO/UDF disc images and zstd files directly; the archive is read into memory and its entries are decoded straight from RAM, so viewing it writes no extracted image files to disk.
- **Encrypted archives**: a dialog asks for the password and caches it for the current session.
- **Nested archives**: an archive inside an archive is read in place at any depth, with per-layer passwords.
- **Solid and extract-first formats**: compressed tarballs (TGZ, TAR.GZ, TAR.ZST, TAR.BZ2, TAR.XZ), solid EGG and ZPAQ are extracted once into a configurable temp directory and then opened as a folder.
- Archives behave like ordinary folders at the navigation level: their images are flattened into one ordered sequence, and `[` / `]` jump to the previous or next sibling folder or archive.

### Comic and manga reading

- **Two-page spread mode** with automatic wide-spread detection, so a double-page spread gets the full screen.
- One-key switch between left-to-right and right-to-left (manga) reading direction, plus a cover offset that keeps later spreads aligned.
- Five zoom modes (actual size, fit to window, fit to width, fit to height, shrink large images only) and switchable resampling filters (nearest-neighbor, bilinear, Catmull-Rom, Lanczos3) for pixel art, photos and long webtoons.

### Viewing controls and metadata

- Animated GIF, APNG and WebP playback with pause and frame stepping.
- Temporary rotate, flip and EXIF auto-orientation of the rendered view; reset in one shortcut.
- Slideshow with interval, shuffle and loop settings; the cursor and control bar hide during playback.
- Immersive window with an auto-hiding centered bottom bar; transparency background choices include checkerboard, white, black and a custom color.
- EXIF and properties panel (dimensions, file size, color space, compression ratio, camera model, aperture, shutter, ISO, focal length, capture time) with an OpenStreetMap link when GPS data is present.
- Bookmarks for an image or a specific archive page, sorting by name / date / size / type, jump-to-first / last, and configurable behavior at the first and last image.
- File operations: move to Trash, delete permanently with confirmation, rename, copy the decoded bitmap, copy the full path, and reveal the current file in Explorer / Finder / the Linux file manager.

### Consistent controls everywhere

Keyboard shortcuts match the Windows original on all three platforms, including the physical Ctrl, Alt and Shift keys on macOS. The CLI exposes the same view modes, paging and slideshow for scripting and file associations.

## Supported image formats

| Category | Formats | Notes |
| --- | --- | --- |
| Common raster | JPEG, PNG, APNG, GIF, BMP, WebP, TIFF, TGA, PSD, ICO | Animated GIF / APNG / WebP playback and frame stepping; multi-page TIFF paging |
| Modern high-compression | AVIF, HEIC / HEIF, JPEG XL (JXL) | Pure-Rust decoding paths for HEIF-family and JXL |
| Camera RAW | CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2, PEF, SRW | Fast embedded-preview extraction, with full-size decoding when needed |

EXIF Orientation is applied automatically, and the EXIF panel shows shooting parameters for photos and RAW files.

## Supported archive formats

| Browsed in place (no extraction) | Extracted once, then opened as a folder |
| --- | --- |
| ZIP, ZIPX, CBZ, RAR, CBR, 7z, CB7, TAR, ZST/ZSTD, LZH/LHA, CAB, ALZ, EGG (non-solid), ISO, UDF | TGZ, TAR.GZ, TAR.ZST/TZST, TAR.BZ2/TBZ2, TAR.XZ/TXZ, solid EGG, ZPAQ |

In-place archives stay in memory: entries are read into RAM and decoded there, with no image files unpacked to disk. Encrypted and nested archives are supported on the in-place path. Opening an extract-first archive prompts for extraction first, because browsing such an archive in place would write heavily to disk; the temp directory is configurable in Settings.

## Build from source

Peekly is pre-release (`0.1.0`); build it from a checkout of this repository with a current stable Rust toolchain (edition 2024):

```sh
cargo build --release
./target/release/peekly /path/to/an/image-or-folder
```

On Linux, the `eframe` build uses the X11 and Wayland features, so the usual system development packages for windowing and OpenGL may be needed. The release profile uses `opt-level = 3`, thin LTO and a single codegen unit.

## Usage and command-line options

```
peekly [<switches>...] <path> [<path>...]
```

Pass a single image, a directory, an archive, or several paths merged into one browsing session. Opening a single image also scans its directory and starts at that file; drag-and-drop and "Open With" work the same way.

| Switch | Behavior |
| --- | --- |
| `-r` | Scan subdirectories recursively |
| `-page:{n}` | Jump to a 0-based page index |
| `-select:{name}` | Select an entry in the list (`archive path\|in-archive filename` for archives) |
| `-mode:{MODE}` | Initial view mode: `fit2window`, `100`, `fit2width`, `fit2height`, `l2r`, `r2l` |
| `-ss` / `-ss:{seconds}` | Start a slideshow, optionally with an interval |
| `-fullscreen` / `-maximize` / `-fg` | Fullscreen, maximized, or bring the window to front |
| `-rect:A,B,C,D` | Initial window position and size in logical pixels |
| `-p:{password}` | Password for an encrypted archive (the interactive prompt is preferred) |
| `-` | Stop parsing switches; later arguments are paths |

Examples:

```sh
peekly -r ~/Pictures/2026
peekly -mode:r2l -page:0 "~/Comics/volume-01.cbz"
peekly -ss:10 -fullscreen ~/Wallpapers
```

## Keyboard shortcuts

The full shortcut table lives in [docs/specs/PRD.md](docs/specs/PRD.md). The most used ones:

| Action | Shortcut |
| --- | --- |
| Next / previous image | Page Down, ↓, →, Space, wheel down / Page Up, ↑, ←, Backspace, wheel up |
| First / last image, ±10 images | Home / End, Ctrl + Page Down / Ctrl + Page Up |
| Previous / next folder or archive | `[` / `]` |
| Zoom, actual size, fit to window / width | `+` / `-` (or Ctrl + wheel), `0` or `*`, `9` or `1`, `8` |
| Two-page L→R / R→L, swap order | `7` / `6` / `2` |
| Fullscreen, always on top | Alt + Enter, `N`, F11, middle click / Ctrl + A |
| Rotate, flip, reset transforms | Ctrl + R / Ctrl + L, Ctrl + M / Ctrl + F, Alt + ↑ |
| Animated play / pause, frame stepping | `P`, `,` / `.` |
| Open file / folder, close current file | F2 or Ctrl + O, `F`, F4 |
| EXIF panel, bookmarks, settings | Tab, `B` / F3, F5 |
| Slideshow start / stop | Ctrl + 1…9 (seconds), Ctrl + 0 |

## Configuration

Settings are stored as minimal, hand-editable YAML following the XDG base directory spec on every platform:

```
$XDG_CONFIG_HOME/peekly/config.yaml      # defaults to ~/.config/peekly/config.yaml
$XDG_DATA_HOME/peekly/                  # defaults to ~/.local/share/peekly/
```

Keys include `look_ahead`, `cache_memory_mb`, `resample_filter`, `double_page_rtl`, `double_page_cover_offset`, `exif_auto_orient`, `transparent_background`, `slideshow_interval`, `boundary_folder_action`, `boundary_archive_action`, `single_instance` and `temp_dir`. Settings are also editable from the in-app Settings dialog (F5).

## Peekly compared with other image viewers

| | Peekly | Honeyview | Electron-based comic readers |
| --- | --- | --- | --- |
| Platforms | Windows, macOS, Linux | Windows | Windows, macOS, Linux |
| Core | Rust + `eframe`/`egui`, GPU textures | Windows native | Web runtime |
| CBZ / CBR / 7z / RAR browsing | In place, with encrypted and nested archives | In place | Varies by app |
| Look-ahead decoding + bounded LRU cache | Yes, configurable | — | Varies by app |
| Two-page spread with manga (R→L) direction | Yes | Yes | Varies by app |
| HEIC / AVIF / JPEG XL / RAW | Yes | Varies by version | Varies by app |
| Image editing and batch conversion | Out of scope | Limited | Varies by app |

If you are looking for a Honeyview alternative on macOS or Linux, a fast CBZ/CBR reader for large comic libraries, or a Rust image viewer with EXIF and RAW support, Peekly follows the same browsing model with identical shortcuts on all platforms.

## Project status and documentation

Peekly is in active early development. The product contract, full shortcut table, format lists and CLI reference are in [docs/specs/PRD.md](docs/specs/PRD.md); the Rust source is organized around `decode`, `archive`, `cache`, `library`, `app` and `config` modules.
