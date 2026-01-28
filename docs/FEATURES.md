# Alterion Open Deck: feature checklist

Target: the everyday feature set of Microsoft PowerPoint for Microsoft 365
(desktop), matched the way Alterion Open Project matches Microsoft Project.
The long inventory with row IDs is `docs/POWERPOINT-PARITY.md`; this file is
the working checklist, grouped by ribbon tab, with the file that owns each row.

Status: **done**, **partial** (present, something a PowerPoint user expects is
missing, said in the note), **missing**.

Audit of 2026-12-18 (start of the feature pass): `adk-core` exists (model,
`.pptx` read and write with byte-for-byte round trip of what it does not
model, preset geometry, blank templates, undo history). There is no renderer,
no application, no launcher and no packaging. Everything below that needs a
window is therefore **missing** at audit time.

## File backstage

| Feature | Status | Owner |
|---|---|---|
| Open .pptx / .potx / .ppsx | done (core) | `adk-core/src/pptx/mod.rs` |
| Save .pptx (round trip keeps unknown parts) | done (core) | `adk-core/src/pptx/mod.rs` |
| Open / save .odp | missing | `adk-core/src/odp.rs` (stub) |
| Open .ppt (binary) | missing | `adk-core/src/ppt.rs` (stub) |
| New: blank presentation and theme gallery | partial (core builds a blank deck per theme) | `adk-core/src/templates.rs` |
| Home: recent files | missing | |
| Info: properties | missing | |
| Save As with format picker | missing | |
| Export PDF | missing | |
| Export PNG / JPEG / SVG of slides | missing | |
| Print (printer, copies, range, handouts) | missing | |
| Options (general, save, keyboard) | missing | |
| Account and About | missing | |
| AutoRecover snapshots and recovery | missing | |

## Home

| Feature | Status | Owner |
|---|---|---|
| Clipboard: cut, copy, paste shapes and slides | missing | |
| Slides: new slide from layout, duplicate, delete, layout, reset | partial (core add, duplicate, delete, move) | `adk-core/src/presentation.rs` |
| Font: family, size, grow/shrink, bold, italic, underline, strike, colour | partial (core run properties) | `adk-core/src/text.rs` |
| Paragraph: align, bullets, numbering, indent, line spacing | partial (core align only) | `adk-core/src/text.rs` |
| Drawing: insert shape, fill, outline, arrange | partial (core presets, new shape) | `adk-core/src/shape.rs`, `geometry/` |
| Editing: find, replace, select all | missing | `adk-core/src/search.rs` (stub) |
| Undo / redo | partial (core history) | `adk-core/src/history.rs` |

## Insert

| Feature | Status | Owner |
|---|---|---|
| New slide | partial (core) | `adk-core/src/presentation.rs` |
| Table | missing (core reads grid only) | `adk-core/src/table.rs` |
| Pictures | missing (core reads picture shapes) | `adk-core/src/picture.rs` |
| Shapes | partial (core) | `adk-core/src/shape.rs` |
| Text box | partial (core) | `adk-core/src/shape.rs` |
| Header and footer, slide number, date | missing | `adk-core/src/fields.rs` (stub) |
| Hyperlink | missing | `adk-core/src/links.rs` (stub) |
| Chart, SmartArt, video, audio, equation | missing | stubs |

## Design

| Feature | Status | Owner |
|---|---|---|
| Themes gallery (apply theme to deck) | partial (core built-in themes) | `adk-core/src/theme.rs` |
| Slide size (16:9, 4:3, custom) | missing | |
| Format background | missing | `adk-core/src/master.rs` |

## Transitions

| Feature | Status | Owner |
|---|---|---|
| Transition gallery, duration, advance on click / after | partial (core reads) | `adk-core/src/transition.rs` |

## Animations

| Feature | Status | Owner |
|---|---|---|
| Entrance / emphasis / exit effects, order, timing | partial (core counts effects) | `adk-core/src/timing.rs` |

## Slide Show

| Feature | Status | Owner |
|---|---|---|
| From beginning, from current slide | missing | |
| Keyboard navigation, black/white screen, end show | missing | |
| Presenter view | missing | |
| Hide slide | partial (core flag) | `adk-core/src/presentation.rs` |

## Review

| Feature | Status | Owner |
|---|---|---|
| Spelling | missing | `adk-core/src/spelling.rs` (stub) |
| Comments | missing | `adk-core/src/comments.rs` (stub) |

## View

| Feature | Status | Owner |
|---|---|---|
| Normal view: thumbnails, slide, notes | missing | |
| Slide sorter | missing | |
| Outline view | missing | |
| Notes page, reading view | missing | |
| Zoom, fit to window | missing | |
| Ruler, gridlines, guides | missing | |
| Light and dark interface theme | missing | |

## Platform

| Feature | Status | Owner |
|---|---|---|
| Keyboard shortcuts (rebindable) | missing | |
| Settings persistence | missing | |
| Launcher | missing | |
| CI workflow, packaging | missing | |
| Web (wasm) build and host bridge | missing | |
