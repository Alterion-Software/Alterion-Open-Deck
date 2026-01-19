# Microsoft PowerPoint parity inventory: Alterion Open Deck

Written 2026-12-15. Target: PowerPoint for Microsoft 365, desktop (Windows).
Nothing of Open Deck exists yet, so every row is **Missing**. This file is the
checklist the work packages in `docs/PLAN.md` are measured against. Update a
row's status when code lands, and name the file and line that does it, the
way `alterion-open-docs/docs/WORD-PARITY.md` does.

Status key (same as the Word and Project audits):

- **Done**: present and behaves like PowerPoint in the ways that matter.
- **Partial**: present, but something a PowerPoint user expects is missing.
- **Missing**: no implementation.
- **N/A**: needs a Microsoft account, Microsoft cloud service or Copilot. Not counted.

The last column, "Reusable from siblings", names code that already does the
same job in a sibling app. Paths are short:

- `P:` is `alterion-open-project/crates/`
- `D:` is `alterion-open-docs/crates/`
- `S:` is `alterion-open-sheets/crates/`
- `shell:` is the shared crate that Phase 0 of `PLAN.md` creates. A row marked
  `shell:` is code that moves there, then Open Deck gets it for free.

A dash in that column means nothing in the siblings helps. Write it new.

Notes on the sibling state (checked 2026-12-15 by diff and grep):

- Open Docs and Open Sheets carry the same shell files. Most are identical
  once the product name is replaced (see the table in `PLAN.md` section 2).
- Open Docs is being edited by its Word P0 agent right now. Several of its
  `aod-core` files (`doctheme.rs`, `tables.rs`, `search.rs`, `comments.rs`)
  are empty stubs owned by later Word packages. Rows that point at them say
  "stub".
- `D:aod-render` is a headless copy of the Docs measuring and PDF code.
  Nothing depends on it. It is the closest thing to the renderer Open Deck needs.

---

## 1. File tab (Backstage)

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| F-01 | Backstage frame: left rail, pages, back arrow, Esc closes | Missing | shell: from `D:aod-app/src/backstage.rs` (same as `S:aos-app/src/backstage.rs` after brand) |
| F-02 | Home page: recent files, pinned, new from template strip | Missing | `D:aod-app/src/backstage.rs` Home page |
| F-03 | New: blank presentation | Missing | `D:aod-app/src/backstage.rs` New page |
| F-04 | New: template gallery, theme thumbnails | Missing | `D:aod-core/src/doctemplates.rs` (pattern), `D:aod-app/src/preview.rs` (thumbnails) |
| F-05 | New: search online templates | N/A | |
| F-06 | Open: recent, browse, pinned folders | Missing | `D:aod-app/src/backstage.rs` Open page |
| F-07 | Open: Open and Repair | Missing | |
| F-08 | Info: properties (title, author, tags, comments) | Missing | |
| F-09 | Info: Protect Presentation (mark as final, encrypt with password) | Missing | `D:aod-core/src/crypt.rs` (stub) |
| F-10 | Info: Inspect Presentation (document inspector, hidden data) | Missing | |
| F-11 | Info: Check Accessibility | Missing | |
| F-12 | Info: Check Compatibility | Missing | |
| F-13 | Info: Compress Media, Optimize Media Compatibility | Missing | |
| F-14 | Info: Manage Presentation (recover unsaved) | Missing | shell: `recovery.rs` |
| F-15 | Info: version history | Missing | shell: `versions.rs`, `cloud/` (from `P:aop-app/src/versions.rs`) |
| F-16 | Save, Save As, format picker | Missing | `D:aod-app/src/backstage.rs` `Format` |
| F-17 | Save a Copy | Missing | `D:aod-app/src/backstage.rs` |
| F-18 | AutoSave and AutoRecover interval | Missing | shell: `recovery.rs` |
| F-19 | Print: printer list, copies, send | Missing | shell: `spooler.rs` (CUPS and PowerShell) |
| F-20 | Print: slide range, custom range, selection, current slide | Missing | `D:aod-app/src/backstage.rs` `set_range` |
| F-21 | Print: Full Page Slides, Notes Pages, Outline | Missing | |
| F-22 | Print: Handouts (1, 2, 3, 4, 6, 9 per page, horizontal or vertical) | Missing | |
| F-23 | Print: frame slides, scale to fit paper, high quality, print comments, print ink | Missing | |
| F-24 | Print: colour, grayscale, pure black and white | Missing | |
| F-25 | Print: collated, one sided or duplex, orientation | Missing | |
| F-26 | Print preview with page stepping | Missing | shell: `preview.rs` (`Geometry`, `page_marks`, `paint_marks`) |
| F-27 | Export: Create PDF/XPS (PDF part) | Missing | `D:aod-app/src/docpdf.rs`, `D:aod-render` |
| F-28 | Export: PDF options (range, notes, handouts, hidden slides, tags, PDF/A) | Missing | |
| F-29 | Export: Create a Video (mp4, wmv, quality, timings, narration) | Missing | |
| F-30 | Export: Package Presentation for CD | Missing | |
| F-31 | Export: Create Handouts (send to Word) | Missing | Open Docs `.docx` writer `D:aod-core/src/docx.rs` |
| F-32 | Export: Change file type (pptx, ppsx, potx, pptm, odp, png, jpg, svg, gif, rtf outline) | Missing | |
| F-33 | Export: animated GIF | Missing | |
| F-34 | Share: email as attachment, as PDF | Missing | |
| F-35 | Share: OneDrive link, Teams | N/A | |
| F-36 | Share: Alterion cloud link (Alterion extra) | Missing | shell: `cloud/share.rs`, `cloud/link.rs` |
| F-37 | Account page: sign in, sign out, device | Missing | shell: `cloud/mod.rs`, `cloud/oauth.rs`, `cloud/tokens.rs`, `cloud/device.rs` |
| F-38 | Account page: updates, About | Missing | shell: `updates.rs`, `brand.rs` |
| F-39 | Options: General (theme, user name, start screen) | Missing | shell: `settings.rs` core |
| F-40 | Options: Proofing (AutoCorrect, spelling) | Missing | `P:aop-app/src/dialogs/autocorrect.rs`, `D:aod-core/src/spelling.rs` |
| F-41 | Options: Save (formats, AutoRecover, embed fonts) | Missing | |
| F-42 | Options: Language | Missing | |
| F-43 | Options: Advanced (editing, cut copy paste, image size and quality, display, slide show, print) | Missing | |
| F-44 | Options: Customize Ribbon, Quick Access Toolbar | Missing | `P:aop-app/src/ribbon.rs` (customisation lives there) |
| F-45 | Options: Add-ins, Trust Center | N/A | |
| F-46 | Close, Exit, unsaved changes prompt | Missing | shell: `chrome.rs` `guard_close` |
| F-47 | Single-instance handoff (open file in running copy) | Missing | shell: `handoff.rs` |
| F-48 | Launcher splash window | Missing | shell: from `D:aod-launcher/src/main.rs` |

## 2. Home tab

### 2.1 Clipboard

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-01 | Cut, Copy, Paste (slides, shapes, text) | Missing | gpui `cx.write_to_clipboard` as in `D:aod-app/src/editor/commands.rs` |
| H-02 | Paste options: use destination theme, keep source formatting, picture, keep text only | Missing | `P:aop-app/src/dialogs/clipboard_special.rs` |
| H-03 | Paste Special (formats, picture types, paste link) | Missing | `P:aop-app/src/dialogs/clipboard_special.rs` |
| H-04 | Format Painter (single and sticky) | Missing | |
| H-05 | Clipboard pane | Missing | |

### 2.2 Slides

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-10 | New Slide with layout gallery | Missing | |
| H-11 | Duplicate Selected Slides | Missing | |
| H-12 | Slides from Outline (import text, docx, rtf) | Missing | `D:aod-core/src/docx.rs` reader |
| H-13 | Reuse Slides (insert from another file, keep source formatting) | Missing | |
| H-14 | Layout: change layout of selected slides | Missing | |
| H-15 | Reset slide (placeholders back to layout) | Missing | |
| H-16 | Delete slide, hide slide | Missing | |

### 2.3 Sections

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-20 | Add Section, Rename Section | Missing | |
| H-21 | Remove Section, Remove Section and Slides, Remove All Sections | Missing | |
| H-22 | Collapse All, Expand All, move section up or down | Missing | |

### 2.4 Font

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-30 | Font face (theme fonts +Headings, +Body, then all fonts) | Missing | shell: `fonts.rs` (family list, `have`, substitution) |
| H-31 | Font size, Increase and Decrease Font Size | Missing | `D:aod-app/src/ribbon.rs` font group |
| H-32 | Clear All Formatting | Missing | |
| H-33 | Bold, Italic, Underline (styles), Strikethrough (single, double) | Missing | `D:aod-core/src/document.rs` `RunProps` (pattern) |
| H-34 | Text Shadow | Missing | |
| H-35 | Character Spacing (very tight to very loose, custom) | Missing | |
| H-36 | Change Case | Missing | |
| H-37 | Font Color (theme colours with tints, standard, more, eyedropper, gradient) | Missing | colour picker in `D:aod-app/src/ribbon.rs` |
| H-38 | Highlight colour | Missing | |
| H-39 | Superscript, Subscript, offset | Missing | |
| H-40 | Small caps, all caps, equalize character height | Missing | |
| H-41 | Font dialog (Font and Character Spacing tabs, kerning threshold) | Missing | |
| H-42 | Replace Fonts (whole presentation) | Missing | |

### 2.5 Paragraph

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-50 | Bullets (gallery, picture bullet, character bullet, size, colour) | Missing | `D:aod-core/src/lists.rs` (stub) |
| H-51 | Numbering (schemes, start at) | Missing | |
| H-52 | Decrease and Increase List Level (nine levels) | Missing | |
| H-53 | Line spacing (1.0 to 3.0, multiple, exactly, before and after) | Missing | `D:aod-app/src/measure.rs` line height model |
| H-54 | Align left, center, right, justify, distributed | Missing | `D:aod-app/src/measure.rs` |
| H-55 | Columns (count and spacing in a text body) | Missing | |
| H-56 | Text Direction (horizontal, rotate 90, 270, stacked) | Missing | |
| H-57 | Align Text (top, middle, bottom) | Missing | |
| H-58 | Convert to SmartArt | Missing | |
| H-59 | Paragraph dialog (indents, hanging, spacing, tabs) | Missing | `D:aod-app/src/editor/ruler.rs` (indents and tab stops) |
| H-60 | Right-to-left paragraph | Missing | parley handles bidi |

### 2.6 Drawing

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-70 | Shapes gallery (all preset categories) | Missing | `D:aod-core/src/presets.rs`, gallery in `D:aod-app/src/ribbon.rs` |
| H-71 | Arrange menu (order, group, position, align, rotate, Selection Pane) | Missing | |
| H-72 | Quick Styles (theme style matrix for shapes) | Missing | |
| H-73 | Shape Fill, Shape Outline, Shape Effects | Missing | |

### 2.7 Editing

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-80 | Find (match case, whole words) | Missing | `P:aop-app/src/find_replace.rs`, `D:aod-core/src/search.rs` (stub) |
| H-81 | Replace, Replace All | Missing | `P:aop-app/src/find_replace.rs` |
| H-82 | Replace Fonts | Missing | |
| H-83 | Select All, Select Objects, Selection Pane | Missing | |

### 2.8 Voice, Designer, Add-ins

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| H-90 | Dictate | N/A | |
| H-91 | Designer (design ideas) | N/A | Cloud and AI service. A local rule-based layout suggester could be an Alterion extra later |
| H-92 | Copilot | N/A | |

## 3. Insert tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| I-01 | New Slide (same as H-10) | Missing | |
| I-02 | Table: insert by grid | Missing | `D:aod-app/src/ribbon.rs` `table_picker` |
| I-03 | Table: Insert Table dialog, Draw Table | Missing | |
| I-04 | Table: Excel Spreadsheet (embedded) | Missing | `S:aos-core` (grid model), `S:aos-app/src/grid.rs` |
| I-05 | Pictures: This Device | Missing | `D:aod-app/src/editor/commands.rs` `choose_picture`, `insert_picture` |
| I-06 | Pictures: Stock Images, Online Pictures | N/A | |
| I-07 | Screenshot (available windows, screen clipping) | Missing | |
| I-08 | Photo Album (new, edit, captions, frame shape, layout) | Missing | |
| I-09 | Shapes (same set as H-70) | Missing | `D:aod-core/src/presets.rs` |
| I-10 | Icons (bundled SVG library) | Missing | shell: `icons.rs` asset source (the app icon set, not a content library) |
| I-11 | 3D Models (glTF insert, rotate, 3D animations) | Missing | |
| I-12 | SmartArt (graphic gallery, text pane, layouts, styles) | Missing | |
| I-13 | Chart (column, line, pie, bar, area, XY, map, stock, surface, radar, treemap, sunburst, histogram, box, waterfall, funnel, combo) | Missing | `P:aop-app/src/charts.rs` (line, bar, histogram painting) |
| I-14 | Chart data editor (embedded workbook) | Missing | `S:aos-core/src/sheet.rs`, `S:aos-core/src/numfmt.rs`, `S:aos-app/src/grid.rs` |
| I-15 | Zoom: Summary Zoom, Section Zoom, Slide Zoom | Missing | |
| I-16 | Link (hyperlink to file, web page, place in this document, email) | Missing | `P:aop-app/src/dialogs/hyperlink.rs` |
| I-17 | Action (on click, on hover: go to slide, run program, play sound) | Missing | |
| I-18 | Comment (new comment) | Missing | `D:aod-core/src/comments.rs` (stub) |
| I-19 | Text Box (horizontal, vertical) | Missing | `D:aod-app/src/editor/commands.rs` `insert_text_box` |
| I-20 | Header and Footer dialog (date, slide number, footer, don't show on title slide, notes and handouts tab) | Missing | |
| I-21 | WordArt (styles gallery, transform warps) | Missing | |
| I-22 | Date and Time (formats, update automatically) | Missing | |
| I-23 | Slide Number field | Missing | `D:aod-core/src/docfields.rs` (field pattern) |
| I-24 | Object (embed or link file, OLE) | Missing | |
| I-25 | Equation (built-in gallery, ink equation, linear and professional) | Missing | |
| I-26 | Symbol dialog | Missing | |
| I-27 | Video: This Device | Missing | |
| I-28 | Video: Stock, Online Videos | N/A | |
| I-29 | Audio: This Device, Record Audio | Missing | |
| I-30 | Screen Recording | Missing | |
| I-31 | Cameo (live camera feed on slide) | Missing | |
| I-32 | Forms, Get Add-ins | N/A | |

## 4. Draw tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| DR-01 | Select, Lasso Select | Missing | |
| DR-02 | Eraser (stroke, point) | Missing | |
| DR-03 | Pens, Pencil, Highlighter (colour, thickness, effects) | Missing | |
| DR-04 | Ruler | Missing | |
| DR-05 | Ink to Shape, Ink to Text, Ink to Math | Missing | |
| DR-06 | Ink Replay, Convert to Shape | Missing | |
| DR-07 | Draw with Touch, Background (grid) | Missing | |
| DR-08 | Ink saved to file (`p14:` ink parts, `inkml`) | Missing | |

## 5. Design tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| DE-01 | Themes gallery (built-in, browse for themes, save current theme `.thmx`) | Missing | `D:aod-core/src/doctheme.rs` (stub, reads `theme1.xml` for Word later) |
| DE-02 | Apply theme to all or selected slides | Missing | |
| DE-03 | Variants (colour variants of a theme) | Missing | |
| DE-04 | Colors (theme colour sets, customize colours, create new) | Missing | |
| DE-05 | Fonts (theme font pairs, customize fonts) | Missing | |
| DE-06 | Effects (theme effect styles) | Missing | |
| DE-07 | Background Styles (theme background fill matrix) | Missing | |
| DE-08 | Slide Size: Standard 4:3, Widescreen 16:9, custom, orientation | Missing | `P:aop-app/src/dialogs/page_setup.rs` (dialog pattern) |
| DE-09 | Slide Size: maximize or ensure fit when scaling | Missing | |
| DE-10 | Format Background pane (solid, gradient, picture or texture, pattern, hide background graphics, apply to all, reset) | Missing | |
| DE-11 | Designer | N/A | |

## 6. Transitions tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| T-01 | Preview transition | Missing | |
| T-02 | Subtle: Morph, Fade, Push, Wipe, Split, Reveal, Cut, Random Bars, Shape, Uncover, Cover, Flash | Missing | |
| T-03 | Exciting: Fall Over, Drape, Curtains, Wind, Prestige, Fracture, Crush, Peel Off, Page Curl, Airplane, Origami, Dissolve, Checkerboard, Blinds, Clock, Ripple, Honeycomb, Glitter, Vortex, Shred, Switch, Flip, Gallery, Cube, Doors, Box, Comb, Zoom, Random | Missing | |
| T-04 | Dynamic Content: Pan, Ferris Wheel, Conveyor, Rotate, Window, Orbit, Fly Through | Missing | |
| T-05 | Effect Options per transition (direction, shape, by object, word, character for Morph) | Missing | |
| T-06 | Sound (built-in, other sound, loop until next) | Missing | |
| T-07 | Duration | Missing | |
| T-08 | Apply To All | Missing | |
| T-09 | Advance Slide: On Mouse Click, After time | Missing | |
| T-10 | Morph object matching (by name `!!`, by shape, word, character) | Missing | |

## 7. Animations tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| A-01 | Preview animation | Missing | |
| A-02 | Entrance effects (Appear, Fade, Fly In, Float In, Split, Wipe, Shape, Wheel, Random Bars, Grow and Turn, Zoom, Swivel, Bounce, and the More Entrance list of about 40) | Missing | |
| A-03 | Emphasis effects (Pulse, Color Pulse, Teeter, Spin, Grow/Shrink, Desaturate, Darken, Lighten, Transparency, Object Color, Complementary Color, Line Color, Fill Color, Brush Color, Font Color, Underline, Bold Flash, Bold Reveal, Wave) | Missing | |
| A-04 | Exit effects (mirror of entrance) | Missing | |
| A-05 | Motion Paths (lines, arcs, turns, shapes, loops, custom path, edit points, reverse path direction, locked or unlocked) | Missing | |
| A-06 | Effect Options (direction, sequence: as one object, all at once, by paragraph, by level) | Missing | |
| A-07 | Add Animation (several effects on one object) | Missing | |
| A-08 | Animation Pane (list, reorder, timeline bars, play from) | Missing | `P:aop-app/src/gantt.rs` (time bar drawing is close to the pane's timeline) |
| A-09 | Effect Options dialog: Effect tab (sound, after animation, animate text by word or letter, smooth start and end, bounce end, auto-reverse) | Missing | |
| A-10 | Timing tab: Start (On Click, With Previous, After Previous), Delay, Duration, Repeat, Rewind when done | Missing | |
| A-11 | Triggers: on click of a shape, on bookmark in media | Missing | |
| A-12 | Text Animation tab: group text by level, every N seconds, reverse order | Missing | |
| A-13 | Animation Painter | Missing | |
| A-14 | Reorder Animation (move earlier, later) | Missing | |
| A-15 | Chart animation by series, by category | Missing | |
| A-16 | SmartArt animation one by one | Missing | |
| A-17 | Media bookmarks and play, pause, stop, seek effects | Missing | |
| A-18 | Morph (transition based, see T-10) | Missing | |

## 8. Slide Show tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| SS-01 | From Beginning (F5) | Missing | |
| SS-02 | From Current Slide (Shift+F5) | Missing | |
| SS-03 | Present Online | N/A | |
| SS-04 | Custom Slide Show (create, edit, copy, show) | Missing | |
| SS-05 | Set Up Slide Show dialog: presented by speaker, browsed by individual (window), kiosk; loop until Esc; show without narration, animation; disable hardware acceleration; pen and laser colour; slide range or custom show; manual or use timings; monitor; resolution | Missing | |
| SS-06 | Hide Slide | Missing | |
| SS-07 | Rehearse Timings (recording toolbar, keep timings) | Missing | |
| SS-08 | Record (from current, from beginning; narration, ink, laser timings; clear) | Missing | |
| SS-09 | Play Narrations, Use Timings, Show Media Controls (check boxes) | Missing | |
| SS-10 | Monitor choice, Use Presenter View | Missing | |
| SS-11 | Presenter View: current slide, next slide, notes (zoom text), timer, pause and reset, clock, slide navigator grid, zoom into slide, black or white screen, pen and laser, subtitles toggle, swap displays | Missing | |
| SS-12 | Show controls: next, previous, go to slide (number then Enter), last viewed, end show, black (B), white (W), help (F1) | Missing | |
| SS-13 | Pointer options: laser pointer (Ctrl+L), pen (Ctrl+P), highlighter, eraser, keep or discard ink annotations | Missing | |
| SS-14 | Always Use Subtitles, subtitle settings (spoken language, position) | Missing | |
| SS-15 | Live captions and translation | N/A | Cloud speech. Could use a local model later as an Alterion extra |
| SS-16 | Browsed at a kiosk (auto restart after 5 minutes idle) | Missing | |
| SS-17 | Slide show on second monitor with editor still usable | Missing | |

## 9. Record tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| R-01 | Record from current slide, from beginning (camera, microphone, teleprompter view) | Missing | |
| R-02 | Screen Recording (same as I-30) | Missing | |
| R-03 | Export to Video (same as F-29) | Missing | |
| R-04 | Clear recording on current slide, on all slides | Missing | |
| R-05 | Save as Show (`.ppsx`) | Missing | |

## 10. Review tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| RV-01 | Spelling (F7), ignore, add to dictionary | Missing | `D:aod-core/src/spelling.rs` `misspelled_in`, `D:aod-app/src/dictionary.rs` |
| RV-02 | Thesaurus | Missing | |
| RV-03 | Check Accessibility, alt text pane | Missing | |
| RV-04 | Smart Lookup | N/A | |
| RV-05 | Translate | N/A | |
| RV-06 | Language (proofing language of selected text) | Missing | |
| RV-07 | Comments: new, reply, resolve, delete, delete all, previous, next, show pane, @mentions | Missing | `D:aod-core/src/comments.rs` (stub) |
| RV-08 | Modern comments file parts (`p188:` threaded comments) and legacy `p:cmLst` | Missing | |
| RV-09 | Compare (merge another file, reviewing pane, accept and reject) | Missing | `P:aop-core/src/compare.rs` (plan compare pattern), `D:aod-core/src/doccompare.rs` (stub) |
| RV-10 | Hide Ink, Start Inking | Missing | |
| RV-11 | Protect: restrict editing, mark as final | Missing | |
| RV-12 | Live co-authoring (Alterion extra over Alterion cloud) | Missing | shell: `collaborate.rs`, `cloud/live.rs`, `cloud/collab.rs`, server `P:aop-collaborate` |

## 11. View tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| V-01 | Normal view (thumbnails, slide, notes; resizable panes) | Missing | |
| V-02 | Outline View (titles and body text as an editable outline, promote, demote, collapse) | Missing | `D:aod-app/src/editor/navigation.rs` (heading list pattern) |
| V-03 | Slide Sorter (grid, drag to reorder, sections, zoom) | Missing | `D:aod-app/src/preview.rs` (thumbnail drawing) |
| V-04 | Notes Page view | Missing | |
| V-05 | Reading View (in window show, status bar navigation) | Missing | |
| V-06 | Slide Master view (edit masters and layouts, insert layout, rename, preserve, master layout, insert placeholder, title and footers toggles) | Missing | |
| V-07 | Handout Master (slides per page, orientation, header, footer, date, page number) | Missing | |
| V-08 | Notes Master (slide image, body, header, footer) | Missing | |
| V-09 | Ruler | Missing | `D:aod-app/src/editor/ruler.rs` |
| V-10 | Gridlines, grid settings (spacing, snap to grid, snap to other objects, smart guides) | Missing | `P:aop-app/src/dialogs/gridlines.rs` (dialog pattern) |
| V-11 | Guides (drawing guides, add, move, colour, on masters) | Missing | |
| V-12 | Notes pane toggle | Missing | |
| V-13 | Zoom dialog, Fit to Window, zoom slider in status bar | Missing | `D:aod-app/src/workspace.rs` `page_zoom` |
| V-14 | Color, Grayscale, Black and White view | Missing | |
| V-15 | New Window, Arrange All, Cascade, Move Split, Switch Windows | Missing | `P:aop-app/src/workspace/windows.rs` |
| V-16 | Macros (view, record) | Missing | `P:aop-app/src/macros/` (fixed-vocabulary recorder, not VBA) |
| V-17 | Navigation pane (section and slide navigation) | Missing | `D:aod-app/src/editor/navigation.rs` |

## 12. Shape Format tab (Drawing Tools)

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| SF-01 | Insert Shapes gallery, Edit Shape (change shape, edit points) | Missing | `D:aod-core/src/presets.rs` |
| SF-02 | Text Box insert, draw | Missing | |
| SF-03 | Merge Shapes (union, combine, fragment, intersect, subtract) | Missing | |
| SF-04 | Shape Styles gallery (theme styles) | Missing | |
| SF-05 | Shape Fill: solid, gradient (linear, radial, rectangular, path; stops; angle), picture, texture, pattern, no fill, transparency | Missing | |
| SF-06 | Shape Outline: colour, weight, dashes, compound type, cap, join, arrows (begin and end type and size), sketched | Missing | |
| SF-07 | Shape Effects: shadow (outer, inner, perspective), reflection, glow, soft edges, bevel, 3D rotation, presets | Missing | |
| SF-08 | WordArt Styles: text fill, text outline, text effects (shadow, reflection, glow, bevel, 3D, transform warps) | Missing | |
| SF-09 | Alt Text | Missing | |
| SF-10 | Arrange: Bring Forward, Bring to Front, Send Backward, Send to Back | Missing | |
| SF-11 | Align: left, center, right, top, middle, bottom, distribute horizontally and vertically, to slide or selected objects | Missing | |
| SF-12 | Group, Ungroup, Regroup | Missing | |
| SF-13 | Rotate: right 90, left 90, flip vertical, flip horizontal, free rotation handle, rotation snapping with Shift | Missing | |
| SF-14 | Size: height, width, lock aspect ratio, scale, relative to original | Missing | |
| SF-15 | Format Shape pane (Fill and Line, Effects, Size and Properties, Text Box: autofit, margins, wrap, columns) | Missing | |
| SF-16 | Adjustment handles (yellow) for preset geometry | Missing | `D:aod-core/src/presets.rs` (geometry by name, not adjust values yet) |
| SF-17 | Connectors (straight, elbow, curved) that stay attached to connection sites | Missing | |
| SF-18 | Freeform and Scribble drawing, edit points (smooth, straight, corner) | Missing | |
| SF-19 | Set as default shape, default text box, default line | Missing | |
| SF-20 | Selection Pane (names, show or hide, reorder, rename) | Missing | |
| SF-21 | Shape locking (lock position, prevent changes) | Missing | |

## 13. Picture Format tab

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| PF-01 | Remove Background | Missing | |
| PF-02 | Corrections: sharpen, soften, brightness, contrast presets | Missing | |
| PF-03 | Color: saturation, tone (temperature), recolor, set transparent colour | Missing | |
| PF-04 | Artistic Effects | Missing | |
| PF-05 | Transparency | Missing | |
| PF-06 | Compress Pictures (resolution, delete cropped areas) | Missing | |
| PF-07 | Change Picture, Reset Picture | Missing | |
| PF-08 | Picture Styles gallery, Picture Border, Picture Effects, Picture Layout (to SmartArt) | Missing | |
| PF-09 | Crop, crop to shape, aspect ratio crop, fill, fit | Missing | |
| PF-10 | SVG pictures (with PNG fallback), Convert to Shape | Missing | |
| PF-11 | Alt Text | Missing | |

## 14. Table Design and Layout tabs

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| TB-01 | Table Style Options: header row, total row, banded rows, first column, last column, banded columns | Missing | |
| TB-02 | Table Styles gallery (`tableStyles.xml`, theme based) | Missing | |
| TB-03 | Shading, Borders, Effects (cell bevel, shadow, reflection) | Missing | |
| TB-04 | Draw Table, Eraser, pen style and weight | Missing | |
| TB-05 | Insert rows above and below, columns left and right, delete | Missing | `D:aod-core/src/edit.rs` table operations |
| TB-06 | Merge Cells, Split Cells | Missing | `D:aod-core/src/tables.rs` (stub) |
| TB-07 | Cell size, distribute rows and columns | Missing | |
| TB-08 | Cell alignment (horizontal, vertical), text direction, cell margins | Missing | |
| TB-09 | Table size, lock aspect ratio, arrange | Missing | |
| TB-10 | Tab moves between cells, Tab in last cell adds a row | Missing | |

## 15. Chart Design and Format tabs

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| CH-01 | Add Chart Element (axes, titles, data labels, data table, error bars, gridlines, legend, lines, trendline, up/down bars) | Missing | `P:aop-app/src/charts.rs` (axis, labels, rules) |
| CH-02 | Quick Layout, Change Colors, Chart Styles | Missing | |
| CH-03 | Switch Row/Column, Select Data, Edit Data, Refresh | Missing | `S:aos-core` (data grid) |
| CH-04 | Change Chart Type, combo charts, secondary axis | Missing | |
| CH-05 | Format pane for every element (fill, line, number format, axis options) | Missing | `S:aos-core/src/numfmt.rs` (number formats for labels) |
| CH-06 | Chart rendering fidelity for all types in I-13 | Missing | `P:aop-app/src/charts.rs` (line, bar, histogram only) |
| CH-07 | Chart file parts: `chartN.xml`, `chartStyle`, `colors`, embedded `.xlsx` | Missing | `calamine`, `rust_xlsxwriter` already used in `D:aod-core` and `P:aop-core/src/excel.rs` |
| CH-08 | Linked chart data (external workbook) | Missing | |

## 16. SmartArt Design and Format tabs

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| SA-01 | Add Shape, Add Bullet, Text Pane, promote, demote, move up, down, right to left, layout | Missing | |
| SA-02 | Layouts gallery (list, process, cycle, hierarchy, relationship, matrix, pyramid, picture) | Missing | |
| SA-03 | Change Colors, SmartArt Styles, Reset Graphic, Convert to Text or Shapes | Missing | |
| SA-04 | Read the drawing cache (`dsp:` drawing part) so any SmartArt displays even without a layout engine | Missing | |
| SA-05 | Layout engine from `layoutN.xml` definitions | Missing | |

## 17. Media tools (Video Format, Playback, Audio Format)

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| M-01 | Video play in editor and show, poster frame, play controls | Missing | |
| M-02 | Video Styles, shape, border, effects, corrections, color | Missing | |
| M-03 | Trim Video, Trim Audio | Missing | |
| M-04 | Fade In, Fade Out duration | Missing | |
| M-05 | Volume, Start (in click sequence, automatically, when clicked on), play full screen, hide while not playing, loop until stopped, rewind after playing | Missing | |
| M-06 | Play across slides, Play in Background (audio) | Missing | |
| M-07 | Bookmarks (add, remove) | Missing | |
| M-08 | Subtitles: insert captions (`.vtt`) | Missing | |
| M-09 | Linked versus embedded media | Missing | |

## 18. Slide master and layouts engine

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| SM-01 | Presentation, masters, layouts, slides hierarchy (`p:sldMaster`, `p:sldLayout`, `p:sld`) | Missing | |
| SM-02 | Several masters in one file, each with its own layouts and theme | Missing | |
| SM-03 | Placeholder types: title, center title, subtitle, body, object, chart, table, picture, media, clip art, diagram, date, footer, slide number, header, slide image | Missing | |
| SM-04 | Placeholder inheritance: slide `p:ph` matched to layout, then master, by `type` and `idx` | Missing | |
| SM-05 | Property inheritance: geometry, fill, line, text body properties, list styles level 1 to 9 | Missing | |
| SM-06 | Master text styles: `p:titleStyle`, `p:bodyStyle`, `p:otherStyle`, and `p:defaultTextStyle` | Missing | |
| SM-07 | Colour map (`p:clrMap`) on master, override (`p:clrMapOvr`) on layout and slide | Missing | |
| SM-08 | Hide background graphics, follow master background | Missing | |
| SM-09 | Placeholder prompt text ("Click to add title") shown only in edit | Missing | |
| SM-10 | Reapply layout, change layout keeps content by placeholder match | Missing | |
| SM-11 | Preserve master (`preserve="1"`) and unused layout cleanup | Missing | |
| SM-12 | Layout gallery thumbnails rendered from the layout itself | Missing | |
| SM-13 | Copy slides between files: keep source formatting (bring master) or use destination theme | Missing | `P:aop-app/src/dialogs/organizer.rs` (copy between files pattern) |

## 19. Text engine

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| TX-01 | Paragraph and run model (`a:p`, `a:r`, `a:br`, `a:fld`, `a:endParaRPr`) | Missing | `D:aod-core/src/document.rs` (paragraph and run shape) |
| TX-02 | Line breaking, shaping, bidi, fallback fonts | Missing | `D:aod-app/src/measure.rs`, `D:aod-render` (parley), shell: `fonts.rs` |
| TX-03 | Body properties: insets, anchor (top, center, bottom), anchor center, wrap or no wrap, vertical text, rotation | Missing | |
| TX-04 | Autofit: do not autofit, shrink text on overflow (`a:normAutofit fontScale lnSpcReduction`), resize shape to fit text (`a:spAutoFit`) | Missing | |
| TX-05 | Columns in a text body (`numCol`, `spcCol`) | Missing | |
| TX-06 | Bullets: character, auto number schemes, picture bullets, follow text or own font, size, colour | Missing | |
| TX-07 | Indent levels 0 to 8, margin and indent per level, tab stops | Missing | `D:aod-app/src/editor/ruler.rs` |
| TX-08 | Line spacing percent and points, space before and after | Missing | `D:aod-app/src/measure.rs` |
| TX-09 | Character spacing, kerning, baseline offset, caps | Missing | |
| TX-10 | Text fill and outline (gradient text, outlined text), text effects | Missing | |
| TX-11 | Text warp (`a:prstTxWarp`), WordArt | Missing | |
| TX-12 | Fields: slide number, date and time formats, footer | Missing | |
| TX-13 | Hyperlinks on runs and shapes | Missing | |
| TX-14 | Caret, selection, IME, undo per keystroke group | Missing | shell: `controls.rs` `TextInput` (worked `EntityInputHandler`), `D:aod-app/src/editor/surface.rs` |
| TX-15 | Spell check squiggles | Missing | `D:aod-core/src/spelling.rs` |
| TX-16 | AutoCorrect, AutoFormat as you type (fractions, quotes, lists) | Missing | `D:aod-core/src/autocorrect.rs` (stub), `P:aop-app/src/dialogs/autocorrect.rs` |
| TX-17 | Theme fonts (`+mj-lt`, `+mn-lt`, east asian and complex script slots) | Missing | |
| TX-18 | Embedded fonts (read and write `p:embeddedFontLst`) | Missing | |

## 20. Geometry, fills and effects engine

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| GE-01 | All 187 preset geometries with guide formulas (`presetShapeDefinitions.xml`) | Missing | `D:aod-core/src/presets.rs` (a subset, by name) |
| GE-02 | Custom geometry (`a:custGeom` paths, arcTo, quad and cubic bezier) | Missing | |
| GE-03 | Adjust values (`a:avLst`) and handles | Missing | |
| GE-04 | Connection sites, text rectangle per preset | Missing | |
| GE-05 | Solid, gradient, picture, pattern, group fill | Missing | |
| GE-06 | Line dash presets, custom dash, compound lines, arrowheads | Missing | |
| GE-07 | Shadows, glow, soft edges, reflection (raster effects) | Missing | |
| GE-08 | 3D bevel and rotation (approximation) | Missing | |
| GE-09 | Group transforms (`a:grpSpPr` child offset and extent scaling) | Missing | |
| GE-10 | Rotation and flip of shapes, text stays upright rules | Missing | |
| GE-11 | Hit testing on geometry, not bounding box | Missing | |

## 21. Colour and theme engine

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| CL-01 | Theme colour scheme (dk1, lt1, dk2, lt2, accent1 to 6, hlink, folHlink) | Missing | `D:aod-core/src/doctheme.rs` (stub) |
| CL-02 | Colour models: srgbClr, schemeClr, sysClr, prstClr, hslClr, scrgbClr | Missing | |
| CL-03 | Colour transforms: lumMod, lumOff, tint, shade, satMod, alpha, hueOff, and the rest | Missing | |
| CL-04 | Font scheme (major and minor, per script) | Missing | |
| CL-05 | Format scheme (fill, line, effect, background style lists, `idx` references in `p:style`) | Missing | |
| CL-06 | Theme picker gallery and live preview on hover | Missing | |
| CL-07 | Recent colours, eyedropper | Missing | |

## 22. Canvas editing (Normal view)

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| CE-01 | Selection, multi-select with Shift and Ctrl, marquee select | Missing | |
| CE-02 | Move by drag and by arrow keys (nudge, Ctrl for fine) | Missing | |
| CE-03 | Resize handles (8), Shift keeps ratio, Ctrl from center | Missing | |
| CE-04 | Rotation handle, snap to 15 degrees | Missing | |
| CE-05 | Smart guides (align to other shapes and slide center, equal spacing) | Missing | |
| CE-06 | Snap to grid and to guides | Missing | |
| CE-07 | Duplicate by Ctrl+drag, Ctrl+D | Missing | |
| CE-08 | Enter text edit by typing or double click, Esc to leave | Missing | |
| CE-09 | Context menus (shape, text, slide, thumbnail, placeholder) | Missing | shell: `contextmenu.rs` host |
| CE-10 | Undo and redo across all edits | Missing | `D:aod-core/src/history.rs` |
| CE-11 | Thumbnail pane: drag reorder, multi-select, section headers | Missing | |
| CE-12 | Notes pane under slide | Missing | |
| CE-13 | Status bar (slide N of M, language, notes, comments, view buttons, zoom slider, fit) | Missing | `D:aod-app/src/workspace.rs` status bar |
| CE-14 | Keyboard shortcuts per PowerPoint reference | Missing | shell: `keymap.rs` data model |

## 23. Slide show runtime

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| SR-01 | Full-screen borderless window on the chosen display | Missing | shell: `chrome.rs` (window options) |
| SR-02 | Presenter view window on the other display | Missing | |
| SR-03 | Transition renderer (two slide textures blended or transformed over time) | Missing | |
| SR-04 | Animation timeline evaluator (`p:timing` tree) driven by wall clock | Missing | |
| SR-05 | Click, keyboard, wheel and remote (Page Down, Page Up) navigation | Missing | |
| SR-06 | Media playback in show | Missing | |
| SR-07 | Ink on slides during show, kept in file on request | Missing | |
| SR-08 | Hyperlinks and action buttons active in show | Missing | |
| SR-09 | Prevent screen sleep while presenting | Missing | |
| SR-10 | Slide show from a `.ppsx` double click (opens straight into show) | Missing | shell: `handoff.rs` |

## 24. File fidelity

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| FF-01 | `.pptx` read: presentation, slides, layouts, masters, themes, notes, notes master, handout master | Missing | zip and XML reading pattern in `D:aod-core/src/docx.rs` |
| FF-02 | `.pptx` write with unknown parts and unknown elements kept byte for byte (the Word audit found Docs loses content on save; do not repeat it) | Missing | lesson: `D:docs/WORD-PARITY.md` finding 1 |
| FF-03 | Relationships and content types kept consistent on write | Missing | `D:aod-core/src/docx.rs` `to_bytes_over` |
| FF-04 | DrawingML read: `p:sp`, `p:pic`, `p:grpSp`, `p:cxnSp`, `p:graphicFrame`, `mc:AlternateContent` | Missing | `D:aod-core/src/docx.rs` around lines 630 to 800 (`prstGeom`, `a:blip`, EMU sizes) |
| FF-05 | `.pptm` (macros kept, not run) | Missing | |
| FF-06 | `.potx` templates (open as new untitled presentation) | Missing | |
| FF-07 | `.ppsx` (show file) | Missing | |
| FF-08 | `.thmx` theme files | Missing | |
| FF-09 | `.ppt` binary (PowerPoint 97 to 2003) read | Missing | |
| FF-10 | `.odp` read and write (OpenDocument Presentation) | Missing | |
| FF-11 | `.pdf` export (vector text, embedded fonts, links, notes pages, handouts) | Missing | `D:aod-app/src/docpdf.rs`, `D:aod-render` (pdf-writer, font subsetting) |
| FF-12 | Image export: PNG, JPEG, SVG, TIFF, GIF (slide or all slides, chosen resolution) | Missing | |
| FF-13 | Video export: MP4 with timings, transitions and animations | Missing | |
| FF-14 | Outline export and import: RTF, plain text | Missing | `D:aod-core/src/rtf.rs` (stub) |
| FF-15 | Media parts: images (png, jpeg, gif, bmp, tiff, svg, emf, wmf), video, audio | Missing | `image` crate with the same features as `D:aod-app/Cargo.toml` |
| FF-16 | EMF and WMF pictures (common in old decks) | Missing | |
| FF-17 | OLE objects kept and shown by their preview image | Missing | |
| FF-18 | Strict OOXML namespace variant read | Missing | |
| FF-19 | Round trip test corpus (decks made in PowerPoint, Keynote export, Google Slides export, LibreOffice) | Missing | |

## 25. Alterion shell and platform extras (counted)

| ID | Feature | Status | Reusable from siblings |
|---|---|---|---|
| X-01 | Window chrome, title bar, client decorations | Missing | shell: `chrome.rs` (identical in all three apps) |
| X-02 | Ribbon frame (tab strip, groups, buttons, galleries, collapse) | Missing | shell: from `D:aod-app/src/ribbon.rs` (same as Sheets after brand) |
| X-03 | Dialog host, modal and popover primitives | Missing | shell: `dialogs.rs` host, `floating.rs` (identical in all three) |
| X-04 | Controls: Button, Select, Tooltip, Scrollbar, TextInput | Missing | shell: `controls.rs` (union of Docs and Sheets) |
| X-05 | Theme palette light and dark | Missing | shell: `theme.rs` (Docs and Sheets identical) |
| X-06 | Icons | Missing | shell: `icons.rs` (Docs and Sheets identical) |
| X-07 | Welcome screen, licence note | Missing | shell: `welcome.rs` (brand only) |
| X-08 | Application log with summaries | Missing | shell: `applog.rs` (brand only) |
| X-09 | Crash recovery snapshots | Missing | shell: `recovery.rs` |
| X-10 | Updates from GitLab releases, GitHub mirror | Missing | shell: `updates.rs` |
| X-11 | Cloud sign in, device binding, token storage (keyring, DPAPI, Keychain) | Missing | shell: `cloud/` |
| X-12 | Live collaboration and sync server | Missing | shell: `collaborate.rs`, `cloud/live.rs`; server `P:aop-collaborate` (identical to `D:aod-collaborate` after prefix) |
| X-13 | Process names for helpers | Missing | `P:aop-procname` (identical to `D:aod-procname`) |
| X-14 | Packaging: AUR, Linux, macOS, Windows, `install.sh`, `release.sh` | Missing | `alterion-open-docs/packaging/`, `alterion-open-docs/install.sh` |
| X-15 | Launcher binary `alterion-deck-launcher` | Missing | shell: from `D:aod-launcher/src/main.rs` |
