# Peekly - Product Requirements Document (PRD)

## 1. Product Overview

### 1.1 Background and Positioning

Honeyview is a widely loved lightweight image viewer, but it is Windows-only and no longer maintained. Peekly is a clean-room rewrite in Rust that brings it to Windows, macOS, and Linux while preserving the original's snappy performance and familiar feel.

### 1.2 Core Goals

- Performance first: cold start in milliseconds, instant loading and smooth zooming for large images and archives with thousands of pages.
- Viewing, nothing else: drop image editing and batch processing, and focus on image browsing, comic reading, and metadata inspection.
- Consistent controls: use the Windows original's key bindings and interaction logic on every platform, with no OS-specific deviations.

### 1.3 Explicitly Out of Scope

- No destructive editing: no format conversion, batch rename, batch resize, watermarking, or saving modified images; rotation and flipping affect the rendered view only.
- No in-archive directory navigation: you cannot move between subdirectories inside an archive; all images in an archive are flattened into a single sequence.

## 2. Technical and Engineering Requirements

### 2.1 Stack and Performance Architecture

- Core language: 100% Rust for the core logic and rendering pipeline, giving memory safety and high-throughput concurrency.
- Foundation: use the best available crates in today's Rust ecosystem for the rendering pipeline, hardware-accelerated decoding, cross-platform windowing, and async I/O.
- Look-ahead caching: while the current image is on screen, background threads silently decode the next N images and upload them to GPU memory.
- Memory pool: enforce a hard memory ceiling with LRU eviction, so browsing very high-resolution collections cannot trigger an OOM.

### 2.2 Configuration Persistence

- Location: follow the XDG base directory spec on every platform, with no OS-specific config paths.
- Format: minimal YAML with self-explanatory keys, easy to back up, share, and hand-edit.

## 3. Core Functional Requirements

### 3.1 Image and Container Formats

- Standard raster formats: JPEG, PNG, GIF (animated playback and frame stepping), BMP, WebP (static and animated), TIFF (multi-page), TGA, PSD (composited image), ICO.
- Modern high-compression formats: AVIF, HEIC / HEIF, JPEG XL (JXL).
- Camera RAW: fast embedded-preview extraction and full-size decoding for major vendors (CR2, CR3, NEF, ARW, DNG, RAF, etc.).
- Browse archives without extracting:
  - Supported formats: ZIP, RAR, 7Z, LZH, TAR, CBR, CBZ, ALZ, EGG, CAB, TGZ, LHA, ISO, UDF, ZPAQ, ZIPX, ZSTD (see below for solid and extract-first formats).
  - Reading mechanism: ordinary archives are streamed directly from memory. Solid archives and formats that must be extracted as a whole (TGZ / TAR.GZ / TAR.ZST / TAR.BZ2 / TAR.XZ / ZPAQ) cannot be browsed in place; opening one prompts the user to extract it and open the resulting folder, since browsing such an archive would write heavily to disk. The temp directory is used only to materialize nested archives, and its path is configurable in Settings.
  - Encryption and nesting: encrypted archives are supported (a dialog asks for the password, which is cached for the current session); nested archives can be read in place at any depth (when inner and outer passwords differ, prompt layer by layer and cache each one).

### 3.2 Browsing Context and File Management

#### 3.2.1 Entry Points and List Construction

- Single-image entry: opening one image through a file association (double-click), drag-and-drop, "Open With", or the menu automatically scans its directory, builds an ordered list of every supported image, and starts at the opened file. The title bar and info panel show [current index / total] live (1-based).
- Multiple files and folders:
  - When several files are passed at once, only those files enter the current sequence.
  - The "Open Folder" dialog supports selecting multiple folders and offers a one-shot "Include all files in subfolders" checkbox; when checked, all selected directories and their subdirectories are scanned and merged, starting from the first image in sorted order.
- Hierarchy:
  - An archive is equivalent to a single ordinary folder at the navigation level: its images are flattened into one ordered list, and an entry's internal path (`archive name\in-archive directory\file name`) is used only for display and location.
  - Paging inside a multi-image file (such as a multi-page TIFF) is independent of folder navigation and controlled by dedicated shortcuts.

#### 3.2.2 Sorting, Edge Behavior, and Instance Control

- Sorting: by file name by default. The "Sort by" context menu switches between name, modified date, size, and type, each with ascending or descending order. Jump-to-first/last and paging always follow the current list order.
- Edge behavior: Settings lets you configure the action at the first and last image separately for ordinary directories and for archives. Options: ask whether to move to the next folder, wrap to the first file, or jump to the next folder automatically.
- Quick jumping: shortcuts switch directly to the previous or next sibling folder or archive under the parent directory (landing on its first image), or open the "Select Image" dialog to jump to a given page in the current list.
- Instances and closing: multiple windows are allowed by default, with a "Allow only one instance" setting. "Close current file" clears the list and returns to the empty initial screen.

#### 3.2.3 File Operations and Bookmarks

- File management: move to Trash, delete permanently (with mandatory confirmation), rename, copy the current decoded bitmap to the clipboard, copy the full path, and reveal and highlight the current file in the system file manager (Explorer / Finder / File Manager).
- Bookmarks: bookmark the current image or a specific page inside an archive, then restore reading progress from the bookmark list in one click on the next launch.

### 3.3 View Controls and Reading Modes

- Zoom and resampling: five modes - actual size (100%), fit to window, fit to width, fit to height, and shrink large images only (small images are never upscaled beyond 100%). Resampling filters are switchable (nearest-neighbor, bilinear, Lanczos3, etc.) to keep pixel art sharp and photos smooth.
- Two-page comic mode:
  - Show two images side by side; automatically detect wide (spread) images and render them full-screen on their own.
  - One-key toggle between left-to-right (Western / Chinese comics) and right-to-left (manga) reading direction.
  - Optional "cover offset" (first image on its own page) keeps later spreads aligned correctly.
- Temporary geometry transforms: rotate 90 degrees clockwise or counterclockwise, rotate 180 degrees, flip horizontally or vertically, and auto-correct orientation from EXIF Orientation.
- Slideshow: configurable interval (1s - 60s), shuffle, and loop (independent of the list wrap setting). During playback the cursor and control bar are hidden; moving the mouse reveals them temporarily.

### 3.4 UI / UX

- Base layout: borderless immersive window; controls live in a centered bottom bar, and the chrome auto-hides and reappears on hover.
- Alpha background: when viewing images with an alpha channel (PNG / WebP / GIF), switch between a checkerboard, solid white, solid black, or a custom solid color.
- Info panel (EXIF & properties): a shortcut opens a translucent overlay showing basic properties (filename, dimensions, file size, color space, compression ratio) and shooting parameters (camera model, aperture, shutter speed, ISO, focal length, capture time). If GPS coordinates are present, a button opens the online map in the default browser.

## 4. Default Keyboard Shortcuts (Identical on All Platforms)

> **Note**: macOS and Linux map the physical Ctrl, Alt, and Shift keys exactly as Windows does; the macOS Command key is not substituted.

### 4.1 Navigation and Paging

| Action | Default shortcut / mouse | Notes |
| --- | --- | --- |
| Next image | Page Down / ↓ / → / Space / Numpad 0 / wheel down | |
| Previous image | Page Up / ↑ / ← / Backspace / Shift + Space / wheel up | |
| First / last image | Home / End | |
| Forward / back 10 images | Ctrl + Page Down / Ctrl + Page Up | Handy for long collections or comics |
| Previous / next folder or archive | [ / ] | Land on the first image of the sibling unit |
| Previous / next page inside a multi-image file | Alt + Page Up / Alt + Page Down | For internal pages of multi-page TIFF, etc. |

### 4.2 Zoom and View Controls

| Action | Default shortcut / mouse | Notes |
| --- | --- | --- |
| Zoom in / out | `+` (Ctrl + wheel up) / `-` (Ctrl + wheel down) | |
| Actual size (100%) | 0 / * / Ctrl + middle click | |
| Fit to window / fit to width | 9 or 1 / 8 | Fit to width suits webtoons and long screenshots |
| Toggle fullscreen | Alt + Enter / N / F11 / middle click | |
| Toggle always on top | Ctrl + A | |
| Smart two-page (left→right / right→left) / swap two-page order | 7 / 6 / 2 | 7 and 6 enable two-page mode in the given reading direction; 2 swaps the left/right order |

### 4.3 Image Transforms and Animated Image Control

| Action | Default shortcut / mouse | Notes |
| --- | --- | --- |
| Rotate 90° CW / CCW | Ctrl + R (Alt + →) / Ctrl + L (Alt + ←) | Applies to the rendered view only |
| Flip horizontally / vertically | Ctrl + M / Ctrl + F | Applies to the rendered view only |
| Reset all transforms | Alt + ↑ | Restore original orientation and zoom level |
| Animated image: play / pause | P | GIF / APNG / animated WebP |
| Animated image: previous / next frame | , (comma) / . (period) | Frame-by-frame stepping while paused |

### 4.4 Files, Bookmarks, and UI Control

| Action | Default shortcut / mouse | Notes |
| --- | --- | --- |
| Open file / open folder | F2 or Ctrl + O / F | |
| Close current file | F4 | Clear the list and return to the empty initial screen |
| Copy image bitmap / full path | Ctrl + C / Ctrl + Alt + Shift + C | |
| Move to Trash / delete permanently | Delete / Shift + Delete | Permanent delete requires a confirmation dialog |
| Reveal in file manager | Ctrl + Enter | Open the system file manager with the current file selected |
| Add bookmark / edit bookmarks | B / F3 | |
| Show / hide EXIF panel | Tab | |
| Start / stop slideshow | Ctrl + 1~9 / Ctrl + 0 | Ctrl + 1~9 sets a 1~9 second interval |
| Toggle alpha channel handling | Alt + T | Enable / disable transparency for images with an alpha channel |
| Lock top menu / lock bottom menu | `` ` `` / ~ | |
| Open settings / quit | F5 / Esc or X or Ctrl + W | |

## 5. Command-Line Interface (CLI)

Usage: `peekly [<switches>...] <path> [<path>...]` (accepts a single file, directory, or archive, or multiple paths merged into one browsing session).

| Switch | Behavior | Notes |
| --- | --- | --- |
| `-r` | Scan subdirectories recursively | Same as the recursive checkbox in the "Open Folder" dialog |
| `-page:{page_idx}` | Jump to a given page | 0-based index (`-page:0` is the first image, shown as 1 in the UI) |
| `-select:{path_name}` | Select a given entry in the list | For archive entries: `archive path\|in-archive filename` |
| `-mode:{MODE}` | Set the initial view mode | fit2window, 100, fit2width, l2r, r2l |
| `-ss` / `-ss:{time}` | Start a slideshow | `-ss:10` means a 10-second interval |
| `-fullscreen` / `-maximize` / `-fg` | Fullscreen / maximized / bring window to front | Can be combined |
| `-rect:A,B,C,D` | Set initial window position and size | Logical pixels on all platforms |
| `-p:{password}` | Pass a password for an encrypted archive | Plaintext passwords are exposed in the system process list; the interactive prompt is preferred |
| `-` | Stop parsing switches | Every argument after it that starts with `-` is treated as a regular file path |
