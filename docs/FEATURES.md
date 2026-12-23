# Alterion Open Deck: feature checklist

Target: the everyday feature set of Microsoft PowerPoint for Microsoft 365
(desktop), matched the way Alterion Open Project matches Microsoft Project.
The long inventory with row IDs is `docs/POWERPOINT-PARITY.md`; this file is
the working checklist, grouped by ribbon tab, with the file that owns each row.

Status: **done**, **partial** (present, something a PowerPoint user expects is
missing, said in the note), **missing**.

Audit of 2026-12-18 (start of the feature pass): `adk-core` existed (model,
`.pptx` read and write with byte-for-byte round trip of what it does not
model, preset geometry, blank templates, undo history). There was no
renderer, no application, no launcher and no packaging.

Feature pass of 2026-12-18: `adk-render` (one SVG renderer for the editor,
thumbnails, the show, PNG and PDF), `adk-app` (the window, on the shared
Alterion shell) and `adk-launcher` were written. App owners below are under
`crates/adk-app/src/`.

## File backstage

| Feature | Status | Owner |
|---|---|---|
| Open .pptx / .potx / .ppsx | done | `adk-core/src/pptx/mod.rs`, `browser.rs` |
| Save .pptx (round trip keeps unknown parts) | done | `adk-core/src/pptx/mod.rs`, `state.rs` |
| Save As with format picker (.pptx, .potx, .ppsx), overwrite question | done | `browser.rs`, `dialogs.rs` |
| A template opens as a new untitled presentation | done | `state.rs` |
| Open / save .odp | done (pages, size, text with bold, italic, underline, size, colour, font, alignment and lists, common shapes with fill, pictures, notes, hidden slides, tables as tables with their cells' text, column widths and row heights; master drawings, animations, charts, table cell styles and merges are not carried) | `adk-core/src/odp.rs` |
| Open .ppt (binary) | partial (read only: slide size, each slide's title and body text in order, and the drawn shapes besides placeholders: PNG and JPEG pictures, the common basic shapes with fill and line colours, text boxes with their text; no formatting, groups, freeforms, metafile pictures or notes; tested on built files only, no real .ppt to hand) | `adk-core/src/ppt.rs` |
| New: blank presentation and theme gallery | done (four built-in themes, drawn as tiles) | `backstage.rs`, `adk-core/src/templates.rs` |
| Home: recent files | done | `backstage.rs`, `state.rs` |
| Info: statistics, properties, title and author | done | `backstage.rs` |
| Export PDF | done | `browser.rs`, `adk-render/src/pdf.rs` |
| Export PNG of every slide | done | `browser.rs` |
| Export JPEG / SVG, handouts | done (JPEG, SVG, handouts as PDF) | `adk-app/src/browser.rs` |
| Export video, handouts to Word | missing (no video encoder; Word handouts belong with Open Docs) | |
| Print: printer, copies, slide range, layout (slides, notes, outline, handouts 1 to 9), paper, frame, grayscale, preview | done | `backstage.rs`, shell spooler |
| Options: general, display, account, keyboard | done | `backstage.rs` |
| Options: save, proofing, advanced | done (save format, AutoRecover interval; spelling as you type, dictionary; undo levels, end with black slide, export width) | `adk-app/src/backstage.rs`, `settings.rs` |
| Account and About | done | `backstage.rs`, `account.rs` |
| AutoRecover snapshots and recovery | done | `recovery.rs`, `dialogs.rs` |
| Unsaved changes guard on close, new, open | done | `state.rs`, `dialogs.rs` |
| Updates: check, install, skip a version | done | `updates.rs`, `dialogs.rs` |

## Home

| Feature | Status | Owner |
|---|---|---|
| Clipboard: cut, copy, paste shapes (pictures re-linked on paste), text, pictures from other programs | done | `state.rs`, `workspace.rs` |
| Clipboard: paste special, format painter | done (Paste Special: destination theme, picture, text only; Format Painter carries run look, fill and outline) | `adk-app/src/state.rs` |
| Slides: new slide from layout, duplicate, delete, layout, reset | done | `ribbon.rs`, `state.rs` |
| Slides: sections | done (add, rename, remove with or without slides, move up and down; headings in the strip and sorter; written from the model) | `adk-core/src/sections.rs` |
| Font: family, size, grow/shrink, bold, italic, underline, strike, colour, clear formatting | done | `ribbon.rs`, `state.rs`, `adk-core/src/typing.rs` |
| Font: character spacing, case, highlight, shadow | done | `adk-core/src/text.rs`, `typing.rs` (`change_case`) |
| Paragraph: align, bullets, numbering, list level, line spacing, vertical alignment | done | `ribbon.rs`, `adk-core/src/edit.rs` |
| Paragraph: columns, text direction | done (drawn; the caret while typing follows the unturned single-column layout) | `adk-render/src/svg.rs` (`text`) |
| Paragraph: Convert to SmartArt | missing (no SmartArt model) | |
| Drawing: insert shape (20 presets), fill, outline colour and weight, arrange | done | `ribbon.rs`, `state.rs` |
| Drawing: quick styles, gradient and picture fills, effects | done (Quick Styles gallery of 18, gradient and picture fills, shadow, glow and soft edges, all drawn) | `adk-core/src/edit.rs`, `adk-render/src/svg.rs` |
| Editing: find, replace, replace all, match case, whole words, select all | done | `dialogs.rs`, `adk-core/src/edit.rs` |
| Undo / redo with step names, typing as one step | done | `state.rs`, `adk-core/src/history.rs` |

## Editing on the slide

| Feature | Status | Owner |
|---|---|---|
| Select, add to selection, marquee select, Tab through shapes | done | `canvas.rs` |
| Move (drag, arrow keys, Shift keeps it straight), resize (eight handles, Shift or a picture corner keeps proportion), rotate (handle, Shift snaps to 15 degrees) | done | `canvas.rs` |
| Type in place: caret, selection by mouse and Shift+keys, word and line movement, Enter, Shift+Enter, Tab list levels, double and triple click | done (one click in an empty placeholder takes the caret and hides its prompt; a double click starts typing and takes the word; a second click on a selected shape types; a letter typed with a shape selected types in it) | `canvas.rs`, `adk-core/src/typing.rs` |
| Text box grows with its text | done | `state.rs` |
| Input method (IME) composition | done (the slide canvas is the platform's input handler while typing: composition shows in the text and commits in place; the candidate window sits under the shape, not at the caret; not yet tried with a real IME on each platform) | `adk-app/src/canvas.rs` |
| Spell check as you type | done (red underline from the machine's word lists; see Review) | `adk-app/src/canvas.rs`, `adk-core/src/spelling.rs` |
| Smart guides, snap to grid | done (edges and centres of other shapes and the slide; grid of 1/12 inch) | `adk-app/src/canvas.rs` (`snap_move`) |

## Insert

| Feature | Status | Owner |
|---|---|---|
| New slide | done | `ribbon.rs` |
| Table (rows and columns dialog) | done | `dialogs.rs`, `adk-core/src/edit.rs` |
| Table cell editing in place | done (double-click a cell; Tab and Shift+Tab move between cells; right-click inserts and deletes rows and columns). Cell text is plain: per-run formatting inside a cell is kept but not edited | `adk-app/src/canvas.rs` (`open_cell`) |
| Pictures (PNG, JPEG, GIF), alt text | done | `browser.rs`, `dialogs.rs`, `adk-core/src/edit.rs` |
| Shapes | done | `ribbon.rs` |
| Text box | done | `state.rs` |
| Header and footer: date, slide number, footer, skip title slide, apply or apply to all | done | `dialogs.rs`, `adk-core/src/edit.rs` |
| Hyperlink on text or shape | done | `dialogs.rs`, `adk-core/src/edit.rs` |
| Chart: column, bar, line, pie, with its data; edit data, change type | done (drawn from the chart part's caches; each chart written here embeds a small workbook with the same data, linked by `c:externalData`, so PowerPoint's Edit Data opens it in Excel, and Chart Data rewrites both; no chart styles, axes options or data labels) | `adk-core/src/chart.rs`, `adk-render/src/svg.rs` |
| Icons | done (24 from the icon set, drawn in the first accent as pictures) | `state.rs` |
| Equation | partial (Unicode linear form in a maths face, six common equations or typed; not Office Math, so not built up as PowerPoint draws it) | `state.rs` |
| Video and audio | done (embedded with a poster frame; played in the slide show by the system's player on a click, since gpui has no media decoding; no trims, fades or in-slide playback) | `adk-core/src/media.rs` |
| SmartArt | partial (list, process and cycle inserted as editable shapes in the theme's colours; no SmartArt part, layouts or text pane; SmartArt in files draws as a labelled box) | `state.rs` |
| 3D models | missing (gpui renders no 3D) | |

## Design

| Feature | Status | Owner |
|---|---|---|
| Themes gallery (apply theme to deck) | done | `ribbon.rs`, `adk-core/src/edit.rs` |
| Variants, custom theme colours and fonts | done (four variants of the palette; Colors from the built-in themes or six typed accents; Fonts from pairs or typed) | `adk-core/src/edit.rs`, `ribbon.rs` |
| Slide size (16:9, 4:3, A4, custom, in, cm, mm, pt) | done | `dialogs.rs` |
| Format background: solid colour for a slide, apply to all, reset | done | `ribbon.rs`, `state.rs` |
| Format background: gradient, picture | done (gradient from any accent, picture, apply to all) | `adk-app/src/state.rs` |
| Designer | missing (not planned: needs a service) | |

## Transitions

| Feature | Status | Owner |
|---|---|---|
| Transition gallery (14), effect direction, duration, on click, after, apply to all | done | `ribbon.rs`, `adk-core/src/transition.rs` |
| Played in the slide show | done (fade, push, wipe, cover and the rest drawn as fade or slide; others as fade) | `slideshow.rs` |
| Morph | done (written with a fade fallback; played by pairing shapes across the slides, by a `!!` name, then the same name, then the same text, and moving each pair's box while cross-fading its two pictures, so fill and rotation change by a fade; unpaired shapes fade) | `adk-core/src/transition.rs`, `slideshow.rs` |
| The 3D transitions (Vortex, Gallery and the rest) | missing (gpui draws no 3D) | |

## Animations

| Feature | Status | Owner |
|---|---|---|
| Entrance / emphasis / exit effects, order, timing | done (13 effects; start on click, with or after previous; duration, delay; move earlier and later; written as PowerPoint's timing tree; played in the show and Preview, in the slide's own stacking order) | `adk-core/src/timing.rs`, `ribbon.rs`, `slideshow.rs` |
| Motion paths, triggers, effect options, animation painter | done (paths: lines down, up, left, right, diagonal, arcs and circle, reversible, read and written as `p:animMotion`, curves read as their end points; Fly and Wipe directions as Effect Options; triggers: an effect plays on a click of a shape, written as an interactive sequence, all of a trigger's effects played by its one click; Animation Painter copies a shape's effects to the next shape clicked; no By Letter / By Paragraph text effects and no drawing a custom path by hand) | `adk-core/src/timing.rs`, `adk-core/src/pptx/timing.rs`, `state.rs`, `ribbon.rs` |

## Slide Show

| Feature | Status | Owner |
|---|---|---|
| From beginning (F5), from current slide (Shift+F5) | done | `slideshow.rs` |
| Keyboard navigation, number then Enter, black and white screen, end show, click, wheel | done (PowerPoint's keys: N, Space, Right, Down, Page Down, Enter on; P, Left, Up, Page Up, Backspace back; Home, End; B or full stop, W or comma; G every slide; plus and minus zoom; S pause; Escape or minus ends; Ctrl+P, Ctrl+I, Ctrl+L, Ctrl+E, Ctrl+A tools; E erases; Ctrl+M hides ink; Ctrl+T taskbar; Ctrl+S every slide; no Ctrl+H or Ctrl+U, gpui cannot hide the pointer) | `slideshow.rs` |
| Slide show toolbar and menu | done (bottom left of the audience's slide while the mouse moves, fading after 3 s: back and on chevrons, pens and laser, See All Slides, Zoom, More; a right click opens the show menu: Next, Previous, Last Viewed, See All Slides, Zoom, Presenter View, black and white screen, the pointers, erase ink, pause, End Show) | `slideshow.rs` |
| See All Slides, Zoom into a slide | done (a grid of every slide to pick from; zoom doubles the slide about the point clicked, a click or minus zooms out) | `slideshow.rs` |
| Hidden slides skipped | done | `state.rs` |
| Automatic advance from slide timings | done | `slideshow.rs` |
| Hide slide | done | `ribbon.rs`, `thumbs.rs` |
| Presenter view: current and next slide, notes, timer, clock, slide count | done (PowerPoint's layout in the Alterion theme: Show Taskbar, Display Settings and End Slide Show along the top; the timer with Pause and Restart and the clock over the slide; pens, See All Slides, Zoom, black screen and More under it; round back and on chevrons with "Slide N of M" and a progress bar; the next slide and the notes beside it, with text size buttons; the divider drags. F5 opens it with the audience's slide in a window of its own, full screen on another display or on the same one when there is only one (Use Presenter View on the Slide Show tab turns this off); Escape in either ends both; Swap Presenter View and Slide Show trades the windows' roles and Duplicate Slide Show hides Presenter View. The browser has one window, so there F5 is the slide alone and Presenter View is the page. Subtitles and the camera are not there; not tried live on two screens yet) | `slideshow.rs`, `workspace.rs` |
| Pen, highlighter, laser pointer, eraser, erase ink | done (Ctrl+P, Ctrl+I, Ctrl+L, Ctrl+E, Ctrl+A, E; ink and the laser show in both windows; ink is not kept on the slide) | `slideshow.rs` |
| Rehearse timings | done (kept as each slide's advance-after time) | `state.rs` |
| Record slide show (narration, video) | missing (no audio capture or encoder) | |

## Review

| Feature | Status | Owner |
|---|---|---|
| Spelling: as you type, Review > Spelling, suggestions, Ignore All, Add to Dictionary | done (word lists the machine has, as Open Project; red underline; right-click to change) | `adk-core/src/spelling.rs`, `adk-app/src/dictionary.rs` |
| Comments: shown, new, edit, delete, next and previous, markers on the slide | done (modern comments are read; a changed slide's comments are written in the legacy form; no replies) | `adk-core/src/comments.rs`, `workspace.rs` |

## View

| Feature | Status | Owner |
|---|---|---|
| Normal view: thumbnails, slide, notes pane | done | `workspace.rs`, `thumbs.rs` |
| Thumbnails: click, drag to reorder, keyboard, right-click menu | done | `thumbs.rs`, `contextmenu.rs` |
| Speaker notes, typed under the slide | done | `workspace.rs`, `state.rs` |
| Slide sorter | done | `thumbs.rs` |
| Outline view | done (each slide's title and body typed in place) | `adk-app/src/views.rs` |
| Notes page, reading view | done | `adk-app/src/views.rs`, `slideshow.rs` |
| Zoom (menu, status bar, Ctrl+wheel, Ctrl+= and Ctrl+-), fit to window | done | `canvas.rs`, `workspace.rs` |
| Ruler, gridlines, guides | done (View > Show; remembered between runs) | `adk-app/src/canvas.rs` |
| Slide master editing | done (View > Slide Master: the master and each layout edited as slides; shapes, text, pictures and backgrounds written back on Close Master View; layouts are shown without the master's shapes under them; Insert Layout (a copy of Title Only), Rename and Delete, which refuses a layout slides use or a master's last; no Insert Slide Master or placeholder insertion) | `state.rs`, `adk-core/src/master.rs` |
| Light and dark interface theme | done | shell theme, `backstage.rs` |

## Platform

| Feature | Status | Owner |
|---|---|---|
| Keyboard shortcuts (rebindable, PowerPoint chords) | done | `keymap.rs`, `backstage.rs` |
| Settings persistence | done | `settings.rs` |
| Right-click menus on slide, shape, text and thumbnail | done | `contextmenu.rs` |
| Launcher | done | `adk-launcher` |
| CI workflow | done | `.github/workflows/ci.yml` |
| Packaging (installers) | done (install.sh; tarball, .deb, .rpm, AppImage, AUR; macOS .dmg; Windows NSIS installer; release workflow; signing keys and secrets still to be set) | `install.sh`, `packaging/`, `.github/workflows/release.yml` |
| Web (wasm) build and host bridge | done (builds with web/build.sh on wasm-bindgen 0.2.127, the same as Open Project; web/qa.py smoke test passes headless: load, new deck, type, .pptx and .odp bytes; slides are drawn in the shell's Inter face, the page having no system fonts; single threaded; media downloads instead of playing; spelling has only cached and added words; release-profile size not yet measured) | `adk-app/src/web.rs`, `web/` |

## Known limits of the renderer

- Text is laid out by `adk-render` against the real font metrics, one line
  breaker for the editor, the show, PNG and PDF. Complex scripts that need
  shaping (Arabic, Indic) are drawn but not shaped.
- PDF pages carry slide pictures, not selectable text; notes, outlines and
  handout labels are real text.
- SmartArt and embedded objects draw as a labelled placeholder box; charts draw from their caches (column, bar, line, pie).
  They are kept whole on save, so PowerPoint still shows them.
