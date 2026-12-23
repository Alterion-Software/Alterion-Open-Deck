<div align="center">
    <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.png">
        <img alt="Alterion Logo" src="assets/logo-dark.png" width="400">
    </picture>
</div>

<div align="center">

# Alterion Open Deck

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![GPUI](https://img.shields.io/badge/UI-GPUI-blueviolet?style=flat)](https://www.gpui.rs/)
[![CI](https://github.com/Alterion-Software/Alterion-Open-Deck/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Alterion-Software/Alterion-Open-Deck/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Alterion-Software/Alterion-Open-Deck?include_prereleases&sort=semver&label=release)](https://github.com/Alterion-Software/Alterion-Open-Deck/releases/latest)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS%20%7C%20Web-lightgrey)](#download)
[![Status](https://img.shields.io/badge/status-0.1.0--alpha-cyan)](#not-implemented)

_A free presentation editor. PowerPoint's ribbon and PowerPoint's own files, with a slide show and a presenter view behind them._

</div>

---

## What it does

A desktop presentation editor: slides built from the layouts of the deck's
master, shapes and text edited on the slide, pictures, tables, charts,
transitions, animations, sections, comments and speaker notes, drawn behind a
ribbon that follows Microsoft PowerPoint's layout.

Open Deck has no file format of its own. Decks are saved as `.pptx`, so a file
made here opens in PowerPoint and a file made in PowerPoint opens here. Every
part of a file this version does not understand is written back exactly as it
was read.

The slide show runs full screen with a presenter view on the second display:
the current and next slide, notes, a timer and a clock.

```
cargo run -p adk-app        # launch
cargo test --workspace      # model, .pptx round trips, geometry, rendering
web/build.sh                # the browser build, into web/dist
```

## Layout

```
crates/adk-core     the presentation and its files, no UI
  presentation.rs   the deck: slides, masters, themes, and the package they came from
  pptx/             .pptx, .potx and .ppsx, read and written part by part
  odp.rs            OpenDocument Presentation, read and write
  ppt.rs            PowerPoint 97 to 2003, read only
  shape.rs          shapes, and the preset geometry in geometry/
  text.rs typing.rs text bodies, and typing into one
  theme.rs master.rs themes, masters and layouts
  table.rs chart.rs tables, and charts with their data
  transition.rs     slide transitions
  timing.rs         the animation tree, as the sequence of effects it plays
  media.rs          video and audio on a slide
  comments.rs       comments on a slide
  sections.rs       sections
  edit.rs           edits that reach past one shape
  history.rs        undo and redo, as snapshots
  spelling.rs       known words, and the words of a text body that are not
  templates.rs      the blank presentation and the built-in themes
  units.rs          the units PresentationML counts in, as types that cannot be mixed up
  xml.rs            a small XML tree that writes back what it read

crates/adk-render   slides worked out into what to paint, no windowing
  resolve.rs        what a shape takes from its layout and master
  style.rs colour.rs text styles and colours, worked out down the chain
  layout.rs fonts.rs text broken into lines that fit their box
  svg.rs            a slide drawn as SVG: the one renderer behind the editor,
                    the thumbnails, the show and every export
  raster.rs         that SVG as pixels, for PNG and JPEG
  pdf.rs            slides, notes pages and handouts as PDF

crates/adk-app      the editor on top of the shared app shell
  identity.rs       who the application is, as the shell needs to know
  ribbon.rs         the ribbon tabs and the Quick Access Toolbar
  backstage.rs      File menu: Home, Info, New, Open, Save As, Print, Export, Options
  canvas.rs         the slide being edited
  thumbs.rs         the slide strip, and the Slide Sorter
  views.rs          Outline view and Notes Page view
  slideshow.rs      the show, full screen, and the presenter view
  browser.rs        the application's own file browser
  dialogs.rs        questions and dialogs
  contextmenu.rs    right-click menus
  keymap.rs         the rebindable commands
  recovery.rs       snapshots of unsaved work
  settings.rs       the editor's own sections of the preferences file
  web.rs            the browser build's start, and the page's way in

crates/adk-launcher the splash the menu entry starts

../alterion-open-app-shell   the shell every Alterion application shares:
                    window chrome, theme, controls, the ribbon and File menu
                    frames, the account, updates, recovery, settings, the
                    launcher and the print spooler. Beside this repository.
```

## File formats

| Format | Open | Save |
| --- | --- | --- |
| `.pptx` | yes | yes, the main format |
| `.potx` | yes, as a new untitled presentation | yes |
| `.ppsx` | yes | yes |
| `.odp` | yes | yes |
| `.ppt` | partly: text, pictures and basic shapes | no |
| PDF | | export: slides, notes pages, handouts |
| PNG, JPEG, SVG | | export, one file per slide |

`.odp` carries pages, text formatting, common shapes, pictures, notes and
tables. Master drawings, animations and charts are not carried across.

## Slide show

From the first or the current slide, with the arrow keys, Space, Page Up and
Page Down, B for a black screen and Escape to end. Pens and a laser pointer,
See All Slides and Zoom sit on a toolbar that fades when the mouse is still.

Fourteen transitions play, Morph among them: shapes are paired across the two
slides by name, then by text, and each pair moves while it cross-fades.
Animations play from the file's own timing tree, including motion paths and
triggers.

## In the browser

The same editor compiles to WebAssembly and runs in a page:

```
web/build.sh --release      # size optimised, then wasm-opt
python web/serve.py         # serve web/dist
```

A host page embeds it in an iframe and talks to it over `postMessage`.
`web/adk-host.js` is the bridge and `web/host-example.html` shows it in use.

## Download

Every release on the [releases page](https://github.com/Alterion-Software/Alterion-Open-Deck/releases/latest)
carries a build for each platform, with a `SHA256SUMS` file to check them
against:

| Platform | File |
| --- | --- |
| Linux, any distribution | `alterion-open-deck-<version>-x86_64-linux.tar.gz`, or the `.AppImage` |
| Debian, Ubuntu | `alterion-open-deck-<version>-x86_64-linux.deb` |
| Fedora, openSUSE | `alterion-open-deck-<version>-x86_64-linux.rpm` |
| Older Linux (glibc 2.35, Ubuntu 22.04) | the same files, named `...-x86_64-linux-compat.*` |
| Windows x64 | `AlterionOpenDeck-<version>-setup.exe` |
| macOS, Apple silicon and Intel | `AlterionOpenDeck-<version>.dmg` |

The macOS disk image is not notarised yet, so the first launch needs a right
click on the app and Open, once.

## Building

Open Deck builds against one sibling repository, checked out next to it:

```
alterion-open-deck/           this repository
alterion-open-app-shell/      the shared desktop shell and its patched gpui
                              https://github.com/Alterion-Software/alterion-open-app-shell
```

Then `cargo build --release -p adk-app -p adk-launcher`. Stable Rust is enough.

On Linux gpui also needs the X11, Wayland, xkbcommon and fontconfig
development libraries:

```
# Arch
sudo pacman -S libxcb libxkbcommon libxkbcommon-x11 wayland fontconfig
# Debian, Ubuntu
sudo apt install libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev
# Fedora
sudo dnf install libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel fontconfig-devel
```

The build produces two binaries: `alterion-open-deck`, the editor, and
`alterion-deck-launcher`, the splash that checks for an update and then starts
it. The window is drawn by gpui, so there is no webview on any platform.

## Packaging

`packaging/` holds every route.

```
./install.sh                             # Linux, current user
./install.sh --system                    # Linux, everyone (asks for root once)
./install.sh --build                     # build from source instead of downloading
./install.sh --uninstall                 # remove it again
cd packaging/aur && makepkg -si          # Arch, so pacman owns the files
packaging/linux/package.sh               # Linux tar.gz, .deb, .rpm and .AppImage
packaging/windows/build-installer.sh     # Windows setup.exe, cross-built from Linux
packaging/macos/build-dmg.sh             # macOS universal .app and .dmg
```

Every route lists Open Deck under "Open with" for `.pptx`, `.potx`, `.ppsx`,
`.odp` and `.ppt`, and never makes it the default for any of them. Those types
belong to somebody else, so the choice of default application is left where
the person put it. See [packaging/README.md](packaging/README.md).

## Not implemented

Honest list, kept current. Feature by feature status is in
[docs/FEATURES.md](docs/FEATURES.md), and the long inventory in
[docs/POWERPOINT-PARITY.md](docs/POWERPOINT-PARITY.md).

**Release files are not signed yet.** The checksums are published, but there
is no signature beside them, and the macOS disk image is not notarised.

**SmartArt** is inserted as editable shapes in the theme's colours. There is no
SmartArt part, no layouts and no text pane, and SmartArt in a file draws as a
labelled box.

**Video and audio** are embedded with a poster frame and played by the system's
player on a click. There is no playback inside the slide, no trims and no
fades.

**Exporting a video and recording a show** are absent: there is no encoder and
no audio capture.

**The 3D transitions** (Vortex, Gallery and the rest) are absent, because gpui
draws no 3D.

**PDF pages** carry pictures of the slides, not selectable text.

**`.ppt`** is read only and partial, and has been tested on built files only.

## Settings and recovery

Preferences live in a plain `key = value` file under
`~/.config/alterion-open-deck/`, meant to be edited by hand.

Unsaved work is snapshotted while there are changes. A session that ends
without saving, including a crash or a kill, is offered back on the next start.

## Support

Bugs and feature requests belong in the
[issue tracker](https://github.com/Alterion-Software/Alterion-Open-Deck/issues),
where somebody else with the same problem can find them.

## License

[Apache-2.0](LICENSE).

---

<div align="center">

In partnership with CoralDune Partners

<br>

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/coraldune-mono-white.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/coraldune-mono-black.png">
    <img alt="CoralDune" src="assets/coraldune-mono-black.png" height="48">
</picture>
&nbsp;&nbsp;&nbsp;&nbsp;
<picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/dunespan-mono-white.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/dunespan-mono-black.png">
    <img alt="DuneSpan" src="assets/dunespan-mono-black.png" height="36">
</picture>

</div>
