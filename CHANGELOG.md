# Changelog

All notable changes are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Releases use date versions: `YYYY.MM.DD`, tagged `vYYYY.MM.DD`.

## [Unreleased]

## [2027.01.01]

### Added

- The pencil has a drawing assist for a shaky hand. It removes jitter and waviness, straightens near-straight runs, rounds near-circles and keeps corners. The Smoothing slider sets the strength from 0 (off) to 100. The default is 60.
- Only the part of a pencil stroke near the pointer adjusts while drawing. The part behind it stays as it is, also on release.
- AVIF, HEIC, HEIF and JPEG XL images open. SVG and ICO are now in the folder list and the desktop file.
- `nix flake check` opens a sample of every format with the packaged program.
- `tests/bench.sh` measures drawing latency, view changes, undo, save, image switching and memory.

### Fixed

- Drawing no longer lags on long strokes and large images. A frame redraws only the changing end of the stroke, and an edit or undo uploads only the part of the image it changed.
- Opening an image no longer makes a second full copy of it on the way.
- A fast stroke keeps its shape when frames are slow, since the pointer positions GTK merges are read back.
- Undo keeps only the parts of the image an edit changed, so a long stroke on a large image no longer stores most of it twice.
- Saving and copying a large image take a fraction of the time. The PNG files are somewhat larger.
- A pencil stroke settles once a corner is passed, and the part that can still change is longer, so lines and circles come out smoother.
- The end of a straightened stroke lies on its line, and only a round stroke is closed.
- WebP images open. The wrapper now points at a loader list that includes the WebP loader.

## [2026.12.19]

### Added

- The `latest` branch follows the newest release. Install with `github:as-foss/annoview/latest`.

### Changed

- The color column no longer shows a scrollbar over the colors. The wheel and touchpad still scroll it.
- The color column is as wide as the pencil button and lines up with it on both edges.
- Save writes nothing and shows "No changes to save" when the image has a file and no edits since it was opened or saved. An image without a file is always saved first.
- The header bar has Copy and Save buttons next to the zoom button. They do the same as Ctrl+C and Ctrl+S and do not take keyboard focus.

## [2026.12.14]

### Added

- Next and previous image follow the sort order of the folder in GNOME Files. Without a saved order they use the Files default sort setting, then name order. The Nix package now includes the gvfs client module that reads the saved order.
- The line tool snaps to horizontal, vertical and 45 degree diagonal within 4 degrees. Hold Ctrl to draw freely.
- A dashed guide through the line shows what it lines up with while you drag. It turns blue on a snapped axis and is never saved.

### Changed

- Next, previous and the image after Trash keep the window size and position. The new image is fitted inside the window.
- The window opens at least 60% of the monitor width and height.
- Renamed the app from Shotnote to Annoview. The binary is `annoview`, the app ID is `io.github.sadigaxund.Annoview`, and the desktop file and icon use that ID.
- Settings moved to `~/.config/annoview/settings.json`. Move the old `~/.config/shotnote/` folder by hand.
- `SHOTNOTE_TIMING`, `SHOTNOTE_DUMP` and `SHOTNOTE_SCRIPT` are now `ANNOVIEW_TIMING`, `ANNOVIEW_DUMP` and `ANNOVIEW_SCRIPT`.
- The Unreleased compare link points to `sadigaxund/annoview`.

## [2026.11.27]

### Changed

- Rewrote Shotnote from Python to Rust with gtk4-rs and libadwaita. Every tool, key, menu item and setting of the Python version is kept.
- The image is drawn as a GPU texture. Zoom and pan no longer repaint the image on the CPU.
- Save never overwrites an original. Ctrl+S writes a copy named `<name> (2).png` next to it, and later saves in the same window update that copy.
- Packaging moved from `install.sh` to a Nix flake. The Python version stays in `legacy/`.

### Added

- Image viewer: next and previous image in the folder, rotate, flip, fullscreen, file details and move to trash.
- Capture on Hyprland and other wlroots desktops through `grim` and `slurp`. The same path is the fallback when the portal fails.
- `SHOTNOTE_TIMING=1` prints the time to the first painted frame and exits.
- Desktop entry for png, jpeg, webp, gif, bmp and tiff.

[Unreleased]: https://github.com/AS-FOSS/annoview/compare/v2027.01.01...HEAD
[2027.01.01]: https://github.com/AS-FOSS/annoview/releases/tag/v2027.01.01
[2026.12.19]: https://github.com/AS-FOSS/annoview/releases/tag/v2026.12.19
[2026.12.14]: https://github.com/sadigaxund/annoview/releases/tag/v2026.12.14
[2026.11.27]: https://github.com/sadigaxund/shotnote/releases/tag/v2026.11.27
