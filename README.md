# annoview

<img src="data/icons/io.github.sadigaxund.Annoview.svg" alt="Annoview logo" width="96">

*Take a screenshot, annotate it, keep the notes. Also an image viewer.*

Annoview opens a screenshot straight in an editor with pencil, highlighter, text, shapes and area select.
It is built with GTK4 and libadwaita, and runs on GNOME and Hyprland.

```console
$ annoview
```

## Install

Nix, with flakes. `latest` is the newest release:

```console
nix run github:as-foss/annoview/latest -- some-image.png
```

```console
nix profile add github:as-foss/annoview/latest
```

Update with `nix profile upgrade annoview`.

As a flake input, updated with `nix flake update annoview`:

```nix
annoview.url = "github:as-foss/annoview/latest";
```

Replace `latest` with a tag such as `v2026.12.14` to stay on one release.

The package puts `wl-clipboard`, `grim` and `slurp` on the program's `PATH`.
It installs the desktop entry `io.github.sadigaxund.Annoview.desktop`.
It opens png, jpeg, webp, gif, bmp, tiff, avif, heic, jxl, svg and ico.
An animated GIF or WebP shows its first frame.
Saving always writes PNG.

## Usage

```console
annoview                # capture, then annotate
annoview file.png       # open a file
cmd | annoview -        # read an image from stdin
```

Capture uses the xdg screenshot portal on GNOME.
On Hyprland, or when the portal fails, it runs `grim -g "$(slurp)"`.
Bind it to a key in your desktop, for example `bind = SUPER SHIFT, S, exec, annoview` in `hyprland.conf`.

Ctrl+S never overwrites the file you opened.
It writes a copy named `<name> (2).png` next to it, and later saves in the same window update that copy.
An image from stdin is saved in `~/Pictures/Screenshots`.
Ctrl+S with no edits since the file was opened or saved writes nothing and says so.
The Copy and Save buttons in the header bar do the same as `Ctrl+C` and `Ctrl+S`.

Right-click a tool button for its settings: size, smoothing, opacity, font, fill.
The pencil helps a shaky hand: wobbly lines come out straight, round shapes come out round, and corners stay.
Only the last bit of a stroke adjusts while you draw, and the rest stays put.
A dashed line shows the pointer when the drawn tip lags behind it.
Lower Smoothing to stay closer to your hand, or set it to 0 to turn it off.
Settings are kept in `~/.config/annoview/settings.json`.

## Keys

| Key | Does |
|---|---|
| `P` `H` `T` `S` | Pencil, highlighter, text, select |
| `L` `R` `E` or `O` `G` | Line, rectangle, ellipse, triangle |
| `I` | Pick a color from the image |
| `Shift` while drawing | Square, circle or 45 degree line |
| `Ctrl` while drawing a line | Turn off snapping to horizontal, vertical and diagonal |
| `Enter`, `Shift+Enter`, `Esc` | Place text, new line, cancel |
| `Delete` | Remove the selection |
| `Ctrl+drag` in a selection | Copy it |
| `Ctrl+A` | Select all |
| `Ctrl+Z`, `Ctrl+Y` | Undo, redo |
| `Ctrl+S`, `Ctrl+Shift+S` | Save a copy, Save As |
| `Ctrl+C` | Copy the image or the selection |
| `Ctrl+O`, `Ctrl+N` | Open, new screenshot |
| `Ctrl+W`, `Ctrl+Q` | Close |
| `Ctrl+scroll`, `Ctrl+plus`, `Ctrl+minus` | Zoom |
| `Ctrl+0`, `Ctrl+1` | Fit, actual size |
| Scroll, middle drag, `Space` drag | Pan |
| `Right` or `Page Down` | Next image, in the order Files shows the folder |
| `Left` or `Page Up` | Previous image, in the order Files shows the folder |
| `[` `]` | Rotate left, right |
| `F` `V` | Flip horizontally, vertically |
| `F11` | Fullscreen |
| `Ctrl+I` | File details |

Arrow keys switch images only while nothing is selected or being typed.
Move to Trash is in the File menu.

## Build from source

```console
nix develop
cargo run --release -- some-image.png
cargo test
nix flake check
```

`nix flake check` opens one sample of each format with the built program.

`ANNOVIEW_TIMING=1` prints the milliseconds to the first painted frame and exits.

## License

MIT, see [LICENSE](./LICENSE).
