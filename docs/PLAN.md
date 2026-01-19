# Alterion Open Deck: plan

Written 2026-12-15. Planning only. No crate exists yet.

Alterion Open Deck is a free alternative to Microsoft PowerPoint. It is
written in Rust on raw gpui 0.3.0, like its siblings. "Developed by Chace
Berry". Apache-2.0.

The feature checklist is `docs/POWERPOINT-PARITY.md`. Row IDs from it (for
example `TX-04`) are used below.

## 0. Names and decisions

| Thing | Value |
|---|---|
| Product name | Alterion Open Deck |
| Short name | Open Deck |
| Repository folder | `alterion-open-deck/` |
| Crate prefix | `adk-` (Rust paths `adk_`) |
| Application binary | `alterion-open-deck` |
| Launcher binary | `alterion-deck-launcher` |
| OAuth client id, keyring service slug | `alterion-open-deck` |
| Environment variable prefix | `ADK_` (`ADK_READY_FILE`, `ADK_GO_FILE`) |
| Windows registry key | `HKCU\Software\Alterion\Open Deck` |
| GitLab project | `alterion-software/alterion-open-deck` |
| Native file format | `.pptx`. No private format (see 1.6) |
| Shared base | `alterion-open-app-shell` (Phase 0, decided) |
| AI editing | MCP server in the app, bridge `alterion-mcp deck` (decided, section 2.8) |

### Why `adk-`

The siblings use `aop-`, `aod-` and `aos-`: "ao" plus a letter. Deck cannot
follow that. `aod-` is Open Docs. `aodk-` would work, but `aod` is a prefix
of `aodk`, so `grep aod`, `cargo test -p aod` tab completion and a reader's
eye all catch the wrong app. `aoe-` is free but says nothing about decks.

`adk-` is three letters like the others. It reads as "Alterion DecK". No
sibling string starts with it. A search for `adk_` finds only Open Deck code.

---

## 1. Architecture

### 1.1 Workspace

```text
alterion-open-deck/
  Cargo.toml            workspace, [patch.crates-io] gpui -> alterion-open-app-shell vendor copy
  crates/
    adk-core/           presentation model + pptx/odp read and write. No gpui.
    adk-render/         resolve inheritance, geometry, text layout -> Scene.
                        PDF and raster backends. No gpui.
    adk-app/            gpui binary `alterion-open-deck`
    adk-launcher/       binary `alterion-deck-launcher` (about 30 lines over alterion-launcher)
  docs/
    POWERPOINT-PARITY.md
    PLAN.md
  packaging/            copied from Open Sheets, then names changed
```

There is no `adk-procname` and no `adk-collaborate`. Those come from the
shell workspace (section 2).

### 1.2 Data flow

```text
                 .pptx / .potx / .ppsx / .odp
                            |
                     adk-core::pptx::read
                            v
   +------------------ adk-core::Presentation ------------------+
   | slides, masters, layouts, themes, notes, sections, shows,  |
   | kept parts and unknown XML (written back untouched)        |
   +------------------------------------------------------------+
                            |
                adk-render::resolve (inheritance, colours, fonts)
                            v
                 adk-render::Scene  (display list, in EMU)
       +-----------+-----------+-----------+-------------+
       |           |           |           |             |
  gpui painter  gpui painter  tiny-skia   pdf-writer   tiny-skia frames
  (canvas,      (show,        raster      (PDF export, -> ffmpeg
   sorter)       presenter)   (PNG, JPEG,  print)       (video export)
                              thumbnails)
```

One renderer. Five consumers. The canvas, the thumbnails, the slide show,
PDF and image export all draw the same `Scene`. A slide cannot look one way
in the editor and another way in the PDF, because there is only one place
that decides how it looks.

### 1.3 `adk-core`: the presentation model

Plain Rust. No gpui, no fonts, no pixels. Fully testable headless.

```text
Presentation
  slide_size: Size<Emu>             (default 12192000 x 6858000, 16:9)
  masters: Vec<Master>
  slides: Vec<Slide>
  sections: Vec<Section>            (name, slide ids)
  notes_master, handout_master: Option<...>
  custom_shows: Vec<CustomShow>
  show: ShowSettings                (p:showPr)
  default_text_style: ListStyle     (p:defaultTextStyle)
  props: Properties                 (docProps/core.xml, app.xml)
  kept: KeptParts                   (every part we do not model, byte for byte)

Master   { theme: Theme, clr_map, bg, tree: ShapeTree, layouts: Vec<Layout>,
           title_style, body_style, other_style, kept_xml }
Layout   { name, kind (title, obj, twoObj, ...), clr_map_ovr, bg, tree, kept_xml }
Slide    { id, layout: LayoutRef, clr_map_ovr, bg, tree, hidden,
           transition: Option<Transition>, timing: Option<Timing>,
           notes: Option<Notes>, comments, kept_xml }

ShapeTree = Vec<Shape>
Shape = Sp | Pic | Group | Connector | GraphicFrame | Unknown(RawXml)
  Sp           { nv: NonVisual (id, name, descr, ph: Option<Placeholder>),
                 sp_pr: ShapeProps, style: Option<StyleRefs>, text: Option<TextBody> }
  ShapeProps   { xfrm: Option<Xfrm>, geom: Geometry, fill, line, effects }
  Xfrm         { off, ext: Emu, rot: Angle, flip_h, flip_v, (child off, ext for groups) }
  Geometry     = Preset { name, adjust: Vec<(String, i64)> } | Custom(Paths)
  GraphicFrame = Table | Chart(part ref) | Diagram(part refs) | Ole | Media | Unknown
TextBody { body_pr (insets, anchor, wrap, autofit, columns, vert, warp),
           list_style, paragraphs: Vec<Paragraph> }
Paragraph { props (level, align, indent, spacing, bullet), runs: Vec<Run>, end_props }
Run = Text { props, text } | Break | Field { kind, props, text }
Theme { colours (12 slots), fonts (major, minor, per script), format scheme }
Colour { base: Srgb | Scheme(slot) | Sys | Preset | Hsl, transforms: Vec<ColourTransform> }
Transition { kind, options, duration, sound, advance (click, after ms) }
Timing     { root: TimeNode tree (par, seq, excl; cTn with presets), build list }
```

Units are newtypes so they cannot be mixed by accident:

| Type | Meaning | Source |
|---|---|---|
| `Emu(i64)` | 914400 per inch, 12700 per point, 360000 per cm | every offset and size |
| `Angle(i32)` | 1/60000 of a degree | `rot`, gradient angles |
| `Pct(i32)` | 1/1000 of a percent (100000 = 100%) | colour transforms, spacing |
| `Hpt(i32)` | 1/100 of a point | font size (`sz="1800"` is 18 pt) |

Conversion to pixels happens in one function in `adk-render`, with the zoom
and the window scale. Nothing else converts.

### 1.4 `adk-render`: one renderer

`resolve` walks the inheritance chain for each shape on a slide:

```text
slide shape props
  -> layout placeholder (matched by ph type, then idx)
    -> master placeholder
      -> master txStyles (title / body / other) for text
        -> presentation defaultTextStyle
          -> theme (fonts +mj-lt / +mn-lt, colour slots via clrMap, style matrix idx)
```

It produces a `Scene`: a flat list of `Item`s in slide EMU space.

```text
Item = Path { path: kurbo::BezPath, fill: Paint, stroke: Option<Stroke>, transform }
     | Glyphs { font: FontRef, size, glyphs: [(id, x, y)], paint, transform }
     | Image { image: ImageRef, dest, crop, alpha, transform }
     | Group { items, opacity, clip: Option<BezPath>, transform }
     | Effect { kind (shadow, glow, soft edge, reflection), source: Box<Item> }
     | Media { poster: ImageRef, rect, media: MediaRef }
```

Modules (each one owned by one work package, see 3.3):

- `resolve/`: inheritance, placeholders, `colour.rs` (transforms),
  `fonts.rs` (theme font names).
- `geometry/`: the preset shape engine. It evaluates the guide formulas of
  ECMA-376 `presetShapeDefinitions.xml` (187 shapes). A `build.rs` turns the
  XML into Rust tables, so every preset is data, not code. Custom geometry
  uses the same path evaluator. Check the ECMA licence terms before the XML
  goes into the repository. If it cannot be shipped, generate the tables once
  and commit only the generated Rust.
- `text/`: parley layout of a `TextBody` at a width, with bullets, levels,
  spacing, columns and autofit. It starts as a copy of the ideas in
  `D:aod-app/src/measure.rs` and `D:aod-render`, not the code, because the
  Word model and the DrawingML model differ.
- `scene.rs`: the `Scene` types.
- `pdf.rs`: Scene to PDF. Font subsetting and embedding as in
  `D:aod-app/src/docpdf.rs`.
- `raster.rs`: Scene to RGBA pixels with tiny-skia. Used for PNG and JPEG
  export, the thumbnail cache, video frames, and raster effects
  (shadow, glow, soft edges) that gpui cannot draw.

The gpui painter is the one part that lives in `adk-app` (`paint.rs`),
because it needs a `Window`. It draws `Path` with `PathBuilder`, `Image` with
`img` / `paint_image`, and `Glyphs` as Open Docs does in `preview.rs` today
(positioned runs). A spike in the scaffold decides between `shape_line` per
run and `window.paint_glyph` by glyph id. See risk R2.

### 1.5 `adk-app`: the gpui application

```text
main.rs         alterion_shell::init(IDENTITY) -> applog -> fonts -> theme
                -> window -> Entity<AppState> -> Workspace
identity.rs     the AppIdentity constant (section 2.4)
state/          AppState: the open presentation, selection, undo, view mode
workspace.rs    layout: title bar, ribbon, panes, status bar, overlays
ribbon/         one file per tab (home.rs, insert.rs, design.rs, ...), on the shell ribbon frame
panes/
  thumbs.rs     slide thumbnails pane (virtual list, drag reorder, sections)
  notes.rs      notes pane under the slide
  format.rs     Format Shape / Picture / Background task pane host
  anim.rs       Animation Pane
  selection.rs  Selection Pane
canvas/
  mod.rs        the slide editor: zoom, scroll, fit
  select.rs     hit testing, marquee, multi-select
  handles.rs    resize, rotate, adjust (yellow) handles
  snap.rs       grid, guides, smart guides
  text.rs       caret, selection, IME over parley layout (TextInput pattern from shell controls)
paint.rs        Scene -> gpui (canvas, thumbnails, show, presenter)
views/
  sorter.rs     Slide Sorter
  outline.rs    Outline View
  notes_page.rs Notes Page
  reading.rs    Reading View
  master.rs     Slide Master, Handout Master, Notes Master
show/
  window.rs     full-screen show window on the chosen display
  presenter.rs  presenter view window on the other display
  timeline.rs   wall-clock driver for transitions and animations
  transitions.rs
  ink.rs        pen and laser during the show
dialogs/        one file per dialog, each a gpui view (no shared enum, see 3.3)
backstage/      Open Deck pages for the shell backstage (New, Print, Export)
mcp/            Open Deck's MCP tool sets, one file per area (section 2.8)
```

Thumbnails are not painted live. Each slide renders to a small raster with
`adk-render::raster` on a background thread (`cloud::off_thread` pattern)
and is kept as a gpui `RenderImage` until that slide changes. Forty
thumbnails painted as vector every frame would cost more than the canvas.

The presenter view is a second gpui window. gpui lists displays with
`cx.displays()` and opens a window on a given one. The show window and the
presenter window read the same `Entity<ShowState>`.

### 1.6 File formats

`.pptx` is the native format. Open Project has `.aprj` and Open Docs has
`.aodx` because their models carry things the Microsoft formats cannot hold.
A deck model is a near copy of PresentationML, so a private format would only
add a second save path to keep correct. If collaboration later needs extra
state, it goes in a custom part inside the `.pptx` (`/customXml/` or an
`alterion/` part) that PowerPoint keeps and ignores.

Rule from day one: **the writer never loses what the reader did not
understand.** Unknown parts are kept as bytes. Unknown elements inside a
shape or a slide are kept as raw XML and written back in place. Open Docs
broke this rule and its audit lists the damage (`WORD-PARITY.md` finding 1).

### 1.7 Rust crates

Versions checked on crates.io on 2026-12-15. "Sibling pin" is what Open Docs
uses today. Open Deck starts at the sibling pin wherever code is shared, so
the shell and all four apps resolve one copy. Upgrading to the latest is a
shell task done once for everyone (section 2.7).

| Crate | Latest | Sibling pin | Open Deck uses | Why |
|---|---|---|---|---|
| `gpui`, `gpui_platform` | 0.3.0 (vendored) | 0.3.0 | 0.3.0 via shell vendor | The UI toolkit for all four apps |
| `zip` | 9.9.0 | 9 | `9`, `default-features = false, features = ["deflate"]` | OPC container. Same feature set as `aod-core` |
| `quick-xml` | 0.42.0 | 0.41.0 | 0.41 | Streaming XML read and write. Fast, keeps unknown elements as raw events, already used by `aod-core` |
| `parley` | 0.14.0 | 0.10 | 0.10 | Text layout, line breaking, bidi. Same engine Docs measures with |
| `fontique` | 0.14.0 | 0.10 | 0.10 (`fontconfig-dlopen`) | System font discovery, used by shell `fonts.rs` |
| `skrifa` | 0.50.0 | 0.42 | 0.42 | Font tables and metrics for PDF embedding and autofit |
| `pdf-writer` | 0.16.0 | 0.15 | 0.15 | PDF export. Already proven by `docpdf.rs` |
| `kurbo` | 0.13.1 | none | 0.13 | Bezier paths, arcs to cubics, flattening, hit testing for geometry |
| `image` | 0.25.10 | 0.25 | 0.25 (png, jpeg, gif, bmp, webp, tiff) | Picture decode, picture adjustments, export encode |
| `resvg` / `usvg` | 0.51.0 | none | 0.51 | SVG pictures and icons (`asvg:svgBlip`), SVG to raster |
| `tiny-skia` | 0.12.0 | none | the copy `resvg` re-exports (`resvg::tiny_skia`) | CPU raster backend. Use resvg's re-export so there are not two versions |
| `flate2` | 1.1.11 | 1.1 | 1.1 | Compressed PDF streams |
| `calamine` | 0.40.0 | 0.39 | 0.39 | Read the workbook embedded in a chart |
| `rust_xlsxwriter` | 0.106.0 | 0.102 | 0.102 | Write the workbook embedded in a chart |
| `rodio` | 0.23.0 | none | 0.23 | Audio playback (slide sounds, audio objects) |
| `symphonia` | 0.6.1 | none | through rodio | Pure Rust decoders for mp3, aac, flac, wav. No system codec needed |
| `gstreamer`, `gstreamer-app` | 0.25.4, 0.25.2 | none | 0.25 behind cargo feature `video` | Video decode to frames for in-app playback. System library, so optional |
| `ffmpeg-sidecar` | 2.7.1 | none | 2.7 | Video export. Drives an `ffmpeg` executable over pipes. No linking, so no LGPL or GPL questions for the binary |
| `uuid` | 1.29.3 | via shell | via shell | Collaboration ids only. Shape ids in pptx are small integers |

Not used, on purpose:

- `ffmpeg-next` 9.1.0: links libav. Licence and build pain on Windows.
- `roxmltree` 0.21.3: a DOM is handy but cannot write. One XML crate is enough.
- `rfd`, `arboard`: gpui already does file pickers and the clipboard.
- No crate reads `.ppt` (binary) or EMF / WMF well. Those are our own code
  (work packages 8 and 5), or an optional LibreOffice headless conversion.

---

## 2. Phase 0: the shared base crate `alterion-open-app-shell` (decided)

The user decided: yes. All four apps move onto one shared base. This phase
runs **before Open Deck is scaffolded**. Open Deck is the first app built on
the shell from line one, and never gets its own copy.

### 2.1 Gate: when Phase 0 may start

Two siblings are being edited right now:

- Open Docs: the Word P0 agent.
- Open Sheets: the scaffold agent.

Phase 0 starts only after **both** have landed. The shell is cut from the
newest Docs and Sheets files, and those agents must not be rewriting the same
files while they move. Open Project is not being edited, so it does not gate
the start, but it migrates last.

### 2.2 What the diff found

Diffed on 2026-12-15, file by file, in two passes: raw, then with the crate
prefix and the product name normalised (`aop_`/`aod_`/`aos_`, "Alterion Open
Project/Docs/Sheets", `alterion-open-*`). Numbers are changed lines after
normalisation. P = Project, D = Docs, S = Sheets. "n/a" = file absent.

| File | P vs D | D vs S | Verdict |
|---|---|---|---|
| `brand.rs` | 0 | 0 | Identical, raw |
| `chrome.rs` | 0 | 0 | Identical, raw |
| `floating.rs` | 0 | 0 | Identical, raw |
| `quiet.rs` | 0 | 0 | Identical, raw |
| `cloud/device.rs` | 0 | 0 | Identical, raw |
| `vendor/gpui`, `vendor/gpui-macros`, `vendor/gpui_platform_linux` | 0 | 0 | Identical, raw (`diff -r`), 11 MB per app |
| `applog.rs` | 0 | 0 | Brand only (startup line) |
| `welcome.rs` | 0 | 0 | Brand only |
| `cloud/oauth.rs` | 0 | 0 | Brand only (page title, client id) |
| `cloud/mod.rs` | 0 | 9 | Brand only, plus Sheets drops the collab submodules |
| `cloud/tokens.rs` | 65 | 0 | D = S. P is older (missing Docs' cfg fixes for the Unix stores) |
| `cloud/collab.rs`, `health.rs`, `live.rs`, `work.rs`, `collaborate.rs` | 0 | n/a | P = D after prefix. Sheets has none yet |
| `cloud/link.rs`, `local.rs`, `share.rs` | 10, 8, 4 | n/a | Near identical, small fixes |
| `spooler.rs` | 7 | 0 | D = S. P differs only in Windows cfg guards |
| `theme.rs` | 46 | 0 | D = S. P has scheduler colours |
| `icons.rs` | 109 | 0 | D = S. P has scheduler icons |
| `fonts.rs` | 220 | 0 | D = S. D added `have` and substitution, P has `include_str!` of its views |
| `viewport.rs` | 256 | 0 | D = S (22 line stub). P has the full virtual list |
| `preview.rs` | 632 | 0 | D = S. P previews a Gantt |
| `contextmenu.rs` | 760 | 0 | D = S. P menus are scheduler menus |
| `dialogs.rs` | 3110 | 0 | D = S (host and shared dialogs). P holds scheduler dialogs |
| `ribbon.rs` | 2906 | 0 | D = S (Sheets still carries the Docs ribbon contents). P differs |
| `backstage.rs` | 3220 | 0 | D = S. P (6277 lines) has scheduler pages |
| `updates.rs` | 8 | 132 | P = D. S reworked the GitLab lookup (path plus numeric id) |
| `controls.rs` | 119 | 114 | All differ. S added EnterBack, EnterEverywhere, Tab for cells |
| `handoff.rs` | 18 | 131 | P near D. S reworked it |
| `recovery.rs` | 67 | 37 | Each app snapshots its own state |
| `settings.rs` | 37 | 218 | Each app has its own fields around a shared core |
| `keymap.rs` | 594 | 470 | Action lists are per app. Data model is shared |
| `main.rs` | 62 | 36 | Per app wiring |
| `workspace.rs` | 466 | 536 | Per app layout |
| `state.rs` | 4971 | 8395 | Per app. Stays in the app |
| `versions.rs`, `dictionary.rs`, `macros/` | 15, 53, large | n/a | P and D only |
| launcher `main.rs` | 147 | 95 | Same window, different side-panel drawing and names |
| `*-procname` crate | 0 | n/a | P = D |
| `*-collaborate` server crate (4501 lines) | 0 | n/a | P = D after prefix |
| `packaging/release.sh` | 7 | 282 | P near D. S rewrote parts |
| `install.sh` | 76 | 220 | Diverging |

Two findings that make the case on their own:

1. **Fixes do not travel.** `cloud/tokens.rs` in Project is 65 lines behind
   Docs. `updates.rs` in Sheets is 132 lines away from Docs. Every copy is a
   place where a security or update fix is made once and forgotten three
   times.
2. **Copies carry the wrong identity.** Open Docs still uses the `aop://`
   link scheme in `handoff.rs` and `cloud/share.rs`. All three apps read
   `AOP_LOG_VERBOSE` and `AOP_TEST_ISSUER`. A shell with one `AppIdentity`
   makes these impossible to get wrong.

### 2.3 Name and location

```text
/mnt/secondary/Documents/Alterion/Projects/Platform/alterion-open-app-shell/
  Cargo.toml                 workspace
  alterion-open-app-shell/            lib: the gpui shell (features: cloud, collab, print, mcp)
  alterion-launcher/         lib: the splash launcher window
  alterion-procname/         lib: from aop-procname (identical to aod-procname)
  alterion-collaborate/      bin + lib: the sync server (P = D after prefix)
  alterion-mcp/              bin: the stdio MCP bridge, `alterion-mcp <app>` (section 2.8)
  vendor/
    gpui/  gpui-macros/  gpui_platform_linux/     the one patched copy
  README.md  LICENSE (Apache-2.0)  CHANGELOG.md
```

It sits beside `alterion-auth`, `alterion-mpp-parser` and the other shared
crates, as its own git repository (GitLab `alterion-software/alterion-open-app-shell`,
public, because the apps are open source and must build from a clone).

### 2.4 How diverged files are parameterised

Each app defines one constant and hands it to the shell first thing in
`main`:

```text
AppIdentity {
  name:            "Alterion Open Deck"         (title bar, welcome, About, OAuth page, log line)
  short:           "Open Deck"                  (backstage header)
  slug:            "alterion-open-deck"         (OAuth client id, config dir, keyring service,
                                                 seal info strings "<slug>/seal/v1/...")
  env_prefix:      "ADK"                        (ADK_READY_FILE, ADK_GO_FILE)
  url_scheme:      "adk"                        (handoff and share links; replaces the copied aop://)
  registry_key:    r"Software\Alterion\Open Deck"   (Windows token store, under HKCU)
  gitlab_path:     "alterion-software/alterion-open-deck"
  gitlab_project_id: Option<u64>                (Sheets' newer lookup becomes the only one)
  github_mirror:   Option<&str>
  documents:       &[DocumentType { ext, label, mime, opens: bool, saves: bool }]
  accent:          Hsla                          (the one per-app colour in an otherwise shared palette)
  launcher_art:    fn(&mut PaintCx)              (the side-panel drawing in the splash)
  welcome:         WelcomeCopy                   (two paragraphs)
}
```

Shared environment variables lose the app prefix: `ALTERION_LOG_VERBOSE`,
`ALTERION_TEST_ISSUER`. The shell still reads the old `AOP_` names for one
release, then drops them.

Per kind of file:

| Kind | Files | Treatment |
|---|---|---|
| Identical | `brand`, `chrome`, `floating`, `quiet`, `cloud/device`, vendor gpui | Move as is |
| Brand only | `applog`, `welcome`, `cloud/oauth`, `cloud/mod`, `cloud/tokens` (Docs copy), `spooler` (Docs copy) | Move. Every string comes from `AppIdentity` |
| Docs = Sheets, Project older | `theme`, `icons`, `fonts`, `viewport`, `preview`, `contextmenu`, `dialogs` host | Move the Docs copy. App adds its own colours (`theme::extend`), icons (second asset source), menus and dialogs through registration, not edits |
| Frame shared, contents per app | `ribbon`, `backstage` | Shell owns the frame (tab strip, groups, gallery, collapse; rail, pages, Home, Open, Save As, Account, Options shell, About). App supplies tabs and its own pages through a `RibbonHost` and a `BackstageHost` trait |
| Real divergence, small | `controls` (union of Docs and Sheets), `updates` (Sheets' lookup plus Docs' mirror), `handoff` (scheme and file types from identity) | Merge into one, then move |
| Generic over app state | `recovery` (trait `Snapshot`), `settings` (shell `CoreSettings` plus app extension struct), `keymap` (shell `Keymap<A: Action>`) | Move the mechanism. App keeps its data |
| Feature `collab` | `cloud/collab`, `health`, `live`, `link`, `local`, `share`, `work`, `collaborate`, `versions` | Move from Docs. Generic over the change type the app records |
| Feature `mcp` | Open Project's generic MCP layer (transport, token auth, consent dialog, event stream), being written now | Move from Project once it lands. Each app keeps only its tool set (section 2.8) |
| Stays in each app | `state`, `workspace`, `main` (shrinks to about 40 lines), app editors and views, `macros/` | Not moved |

### 2.5 Shared vendor gpui

One copy, in `alterion-open-app-shell/vendor/`. Every app's workspace manifest says:

```text
[dependencies]  alterion-open-app-shell = { git = "https://gitlab.com/alterion-software/alterion-open-app-shell", rev = "<sha>" }
[patch.crates-io]
gpui                = { git = "<same url>", rev = "<same sha>" }
gpui-macros         = { git = "<same url>", rev = "<same sha>" }
gpui_platform_linux = { git = "<same url>", rev = "<same sha>" }
```

Cargo finds a package by name anywhere inside a git repository, so the
vendored crates resolve from the shell repo. CI and a fresh clone build with
no sibling folders present.

On a development machine, each app has a git-ignored `.cargo/config.toml`
that patches the same four crates to the local path
(`../alterion-open-app-shell/...`). A patch in config wins over a patch in the
manifest, so a shell edit is picked up by every app without a commit. The
same trick would fix Open Project's existing `alterion-mpp-parser` path
patch, which breaks on a fresh clone today.

Each app then deletes its own `vendor/` folder (11 MB each).

### 2.6 Migration order

```text
 gate: Docs Word P0 landed  AND  Sheets scaffold landed
   |
 0.1  create crates/alterion-open-app-shell, move vendor gpui, AppIdentity, empty lib
 0.2  move identical + brand-only files (from Docs), merge controls/updates/handoff
 0.3  Open Sheets onto the shell      <- smallest app (29.6k lines), proves the API
 0.3b lift Project's generic MCP layer into feature `mcp`, add bin alterion-mcp
      (gate: Project's MCP work landed). Project switches only its mcp module
      to the shell copy now; the rest of Project still waits for 0.5
   |
   +--> Phase 1: Open Deck scaffold starts here, on the shell from day one
   |    (if 0.3b is late, the scaffold starts anyway and wires MCP when it lands)
   |
 0.4  Open Docs onto the shell        <- between two Word packages, shell files frozen meanwhile
 0.5  Open Project onto the shell     <- last: most diverged (backstage, ribbon, dialogs)
 0.6  alterion-collaborate replaces aop-collaborate and aod-collaborate
 0.7  shell dependency upgrade (parley 0.14, skrifa 0.50, pdf-writer 0.16) once, for all apps
```

Why this order:

- Sheets first: it is new, small and has few users, and its shell files are
  already equal to Docs'. If the API is wrong, it is cheapest to learn there.
- Deck right after Sheets: it needs a working shell, and a second consumer
  written against the API (not migrated onto it) tests the API from the other
  side.
- Docs next, in a quiet window between Word work packages, because its
  packages touch `ribbon.rs`, `backstage.rs` and `dialogs.rs`.
- Project last: it ships (1.0.8-beta), and its backstage, ribbon and dialogs
  differ by about three thousand lines each. Those become `RibbonHost` and
  `BackstageHost` implementations, which is real work.

Each step's exit check is the siblings' own rule: `cargo clippy --workspace
--all-targets` silent, `cargo check --workspace --target
x86_64-pc-windows-gnu` silent, tests green, no `#[allow]` added.

#### Progress

As of 2026-12-15:

- [x] 0.1 Shell created at `alterion-open-app-shell/`, local, no remote.
  Apps depend on it by path. Vendored gpui lives once in its `vendor/`.
  `AppIdentity` is in `alterion_shell::identity`.
- [x] 0.2 Shared files moved, with Sheets' copies as the base and Docs' newer
  behaviour taken for controls (`TextInput::bare`, `Select` opening under
  the control), `floating::popover_below` and `menu_below`, the colour
  picker, the font list, `fonts::system_default` and the Inter Variable fix.
  Updates use Sheets' optional GitLab id plus Docs' GitHub mirror. Ribbon,
  backstage, dialog and welcome frames take host traits. `TextInput` gained
  a masked (password) mode for Docs to port.
- [x] 0.3 Open Sheets on the shell. Its copies and its `vendor/` are gone
  (about 16.2k lines and 11 MB), behaviour unchanged.
- [x] 0.3b `alterion-mcp-base` and the bridge (`alterion-mcp <app>`) live in
  the shell. Open Project points its path dependency there; only its
  manifests changed. Its packaging scripts still build `-p aop-mcp` and need
  pointing at `alterion-mcp`.
- [ ] 0.4 Open Docs onto the shell.
- [x] 0.5 Open Project onto the shell.
  Its copies of the shared modules, its `vendor/` and `aop-procname` are
  gone; the ribbon, welcome, About page, settings, keymap, recovery and
  launcher run through the shell's hosts, and packaging builds the bridge
  from the shell. The shell gained `gitlab_by_path`, `launcher::run_as`,
  `floating::popover`/`menu`, contextual ribbon tabs, `Kit::group_with`,
  `Fit::enabled`, checked menu rows, `Checkbox`, sized and disabled `Select`,
  and `Snapshot::name_of`. Release sources still need the shell's git URL.
- [ ] 0.6 `alterion-collaborate`.
- [ ] 0.7 Dependency upgrade.

### 2.7 Cost

| Step | Effort (agent sessions) | Notes |
|---|---|---|
| 0.1 to 0.2 shell cut | 2 | About 27k lines move per app; most is a move, not a rewrite |
| 0.3 Sheets | 1 | Mostly deleting its copies and fixing `use` paths |
| 0.4 Docs | 1 to 2 | Plus the `aop://` scheme fix |
| 0.5 Project | 2 to 3 | Hosts for its backstage pages, ribbon customisation, scheduler dialogs |
| 0.3b MCP layer | 1 | A move, if Project kept transport, auth, consent and events apart from its tools as planned |
| 0.6 collaborate | 1 | P = D already |
| 0.7 upgrade | 1 | parley 0.10 to 0.14 has API changes in `measure.rs` and `docpdf.rs` |

Ongoing cost: a shell change rebuilds four apps, and a breaking shell API
change touches four repositories. Pinning by `rev` makes that a choice per
app, not a surprise.

What it buys: about 27k lines and 11 MB of vendor code not copied a fourth
time; fixes made once; identity bugs like the copied `aop://` gone; a new
Office app (Open Deck now, Mail later) that starts with only its own code.

### 2.8 MCP server: AI editing of the open document (decided)

Every app gets an MCP server, so an AI assistant can read and edit the
document that is open in the app, live, with the user watching. Open Project
is building it first, right now, with the generic part kept apart from its
tool set. That generic part moves into the shell (step 0.3b).

```text
 AI client (Claude Code, Claude Desktop, ...)
      |  MCP over stdio
      v
 alterion-mcp deck            (bridge binary, from alterion-open-app-shell/alterion-mcp)
      |  reads <config dir>/alterion-open-deck/mcp.token  (mode 0600)
      |  HTTP + event stream to 127.0.0.1:<port from the same file>
      v
 alterion-open-deck (running)
   alterion_shell::mcp        transport, token check, consent dialog, event stream
      |  tool call
      v
   adk-app/src/mcp/*.rs       Open Deck tool sets
      |  every edit
      v
   AppState undo path         one undo step per tool call, recorded like a user edit
```

What lives where:

| Part | Lives in | Notes |
|---|---|---|
| Listener on 127.0.0.1 only, random port | shell `mcp/transport.rs` | Never binds a public interface |
| Token in a 0600 file in the config dir, rotated on each app start | shell `mcp/auth.rs` | Path from `AppIdentity.slug`. Windows: file ACL limited to the user |
| Consent dialog on the first connection from a client | shell `mcp/consent.rs` | Names the client. Allow once, allow for this session, deny. Revocable in Options |
| Event stream (document changed, selection changed, slide changed) | shell `mcp/events.rs` | So the assistant sees edits the user makes |
| Tool registry trait | shell `mcp/registry.rs` | App registers tool sets; shell handles schema, errors, limits |
| Bridge `alterion-mcp <app>` | shell workspace `alterion-mcp/` | `<app>` is `project`, `docs`, `sheets` or `deck`; maps to the slug and the token file |
| Tool sets | each app | Open Deck's below |

Rules for Open Deck tools:

- Every edit goes through the same `AppState` method a ribbon button calls,
  so undo, the change log and collaboration see it. One tool call is one
  undo step.
- Tools address things by stable ids (slide id, shape id), never by list
  position alone, because the user may reorder slides while the assistant
  works.
- Text is passed as paragraphs and runs (a small JSON shape), not raw XML.
- No tool writes files outside the export tools, and export paths go through
  the same consent rules as the rest.

Open Deck tool sets (one file each under `adk-app/src/mcp/`, owned by the
package in brackets):

| File | Tools | Owner |
|---|---|---|
| `deck.rs` | `deck_info` (size, slide count, masters, theme), `get_selection`, `set_selection`, `save`, `undo`, `redo` | Scaffold |
| `slides.rs` | `list_slides`, `get_slide` (shapes, text, notes, layout), `add_slide` (layout, position), `duplicate_slide`, `delete_slide`, `move_slide`, `hide_slide`, `list_sections`, `add_section`, `rename_section` | Scaffold, sections by WP6 |
| `layouts.rs` | `list_layouts`, `set_layout`, `reset_slide`, `list_themes`, `apply_theme`, `set_theme_colours`, `set_theme_fonts`, `set_slide_size`, `set_background` | WP3 |
| `shapes.rs` | `add_shape` (preset, rect), `update_shape` (position, size, rotation, fill, line, effects), `delete_shape`, `group`, `ungroup`, `align`, `distribute`, `reorder` (front, back), `list_presets` | Scaffold (add, update, delete), rest WP2 |
| `text.rs` | `get_text`, `set_text` (paragraphs and runs), `replace_text` (find and replace across the deck), `format_text` (font, size, colour, bold), `set_paragraph` (alignment, bullets, level, spacing), `set_autofit` | Scaffold (get, set), rest WP1 |
| `images.rs` | `insert_image` (path or base64), `replace_image`, `crop_image`, `set_alt_text` | WP5 |
| `tables.rs` | `insert_table`, `set_cells`, `add_row`, `add_column`, `merge_cells`, `set_table_style` | WP7 |
| `charts.rs` | `insert_chart` (type, data), `set_chart_data`, `set_chart_options` | WP10 |
| `notes.rs` | `get_notes`, `set_notes` | Scaffold |
| `transitions.rs` | `list_transitions`, `set_transition` (kind, options, duration, advance), `apply_transition_to_all` | WP4 |
| `animations.rs` | `list_effects`, `get_animations`, `add_animation` (shape, effect, start, delay, duration), `update_animation`, `remove_animation`, `reorder_animation` | WP9 |
| `show.rs` | `start_show` (from slide), `go_to_slide`, `end_show` | WP4 |
| `export.rs` | `export_pdf`, `export_images` (png or jpeg, slides, size), `render_slide` (returns a PNG so the assistant can see its work), `export_video` | Scaffold (`render_slide` from `adk-render::raster`), rest WP8 and WP12 |
| `review.rs` | `list_comments`, `add_comment`, `reply_comment`, `resolve_comment`, `spelling_issues` | WP11 |

`render_slide` matters more than it looks: it is how an assistant checks that
text fits and nothing overlaps, using the same renderer as the screen.

---

## 3. Phases

### 3.1 Phase 1: the scaffold (one agent, after Phase 0 step 0.3)

Goal: the app opens, edits text boxes and shapes, saves and opens `.pptx`,
and runs a slide show. Every later package has a file it owns waiting for it.

**Workspace and wiring**

- Workspace, the four crates of 1.1, `AppIdentity`, shell init, launcher.
- Packaging copied from Open Sheets with names changed. Not released.

**adk-core**

- Every model type from 1.3, complete as types, so packages add behaviour
  and not fields to shared structs.
- Units module (`Emu`, `Angle`, `Pct`, `Hpt`) with tests.
- `pptx::read` and `pptx::write` for: `presentation.xml`, slide list and
  size, slides, layouts, masters, one theme (colours and fonts), notes text,
  `p:sp` with `prstGeom` and `xfrm`, `p:txBody` (paragraphs, runs, bold,
  italic, underline, size, colour, font, alignment, level), `p:pic` with an
  embedded blip, `p:grpSp`.
- Kept parts and raw XML for everything else, written back in place.
- Undo history (snapshot of the touched slide per edit, as `D:aod-core/src/history.rs`).

**adk-render**

- `resolve`: placeholder inheritance and `clrMap`, scheme colours with
  `lumMod`, `lumOff`, `tint`, `shade`, `alpha`.
- `geometry`: the preset engine skeleton with rect, roundRect, ellipse,
  line, triangle, rightArrow, plus `custGeom` paths. Other presets draw as
  their bounding rect with a log line, never as nothing.
- `text`: parley layout with insets, anchor, wrap, alignment, line spacing,
  character bullets. Stored `normAutofit fontScale` is honoured; not
  recomputed yet.
- `scene.rs`, `raster.rs` (for thumbnails).

**adk-app**

- Shell frame, ribbon with Home (font basics, paragraph alignment, new
  slide) and Insert (text box, six shapes, picture).
- Thumbnail pane: list, select, new, duplicate, delete, drag reorder.
- Canvas: select, marquee, move, resize, rotate handle, delete, nudge,
  text editing with caret, selection and IME, undo and redo.
- Notes pane: plain text.
- New blank presentation with a built-in default theme (our own colours and
  fonts, not copied from Microsoft's Office theme).
- Backstage: New, Open, Save, Save As (`.pptx`).
- Slide show: From Beginning and From Current Slide, full screen on the
  current display, next and previous by click, arrows, Space, Page Up and
  Down, B and W screens, Esc to end. Cut transitions only.
- The `paint.rs` spike: glyph painting choice made and written down (R2).
- MCP: shell feature `mcp` switched on, and the scaffold-owned tools of
  section 2.8 (`deck.rs`, `slides.rs` core, `shapes.rs` add, update and
  delete, `text.rs` get and set, `notes.rs`, `export.rs` `render_slide`).
  Every other tool file exists, empty, with its owner in the header.

**Exit check**

- Open five real decks (PowerPoint, Google Slides export, Keynote export,
  LibreOffice, a corporate template). Each displays with no panic.
- Save each unchanged and diff the zip: every part not modelled is byte
  identical.
- Edit a text box, save, open in PowerPoint: no repair prompt.
- clippy and Windows check silent, as the siblings require.

### 3.2 Phase 2: work packages

Twelve packages. They run in parallel after the scaffold. Listed in order of
user value: what a person notices first when they open their own deck.

| # | Package | Parity rows | Owns (all paths under `crates/`) |
|---|---|---|---|
| WP1 | **Text engine and Home text** | H-30 to H-60, TX-01 to TX-18, SF-08, I-21 | `adk-render/src/text/`, `adk-core/src/text.rs`, `adk-core/src/pptx/text.rs`, `adk-app/src/canvas/text.rs`, `adk-app/src/ribbon/home_text.rs`, `adk-app/src/dialogs/font.rs`, `dialogs/paragraph.rs` |
| WP2 | **Shapes, geometry and arrange** | H-70 to H-73, SF-01 to SF-21, GE-01 to GE-11, CE-01 to CE-07 | `adk-render/src/geometry/`, `adk-core/src/shape.rs`, `adk-core/src/pptx/shape.rs`, `adk-app/src/canvas/{select,handles,snap}.rs`, `adk-app/src/ribbon/shape_format.rs`, `adk-app/src/panes/{format,selection}.rs` |
| WP3 | **Themes, masters, layouts, Design** | DE-01 to DE-10, SM-01 to SM-13, CL-01 to CL-07, V-06 to V-08, H-10 to H-16 | `adk-render/src/resolve/`, `adk-core/src/{theme,master}.rs`, `adk-core/src/pptx/{theme,master}.rs`, `adk-app/src/views/master.rs`, `adk-app/src/ribbon/{design,master}.rs`, built-in themes in `assets/themes/` |
| WP4 | **Slide show, presenter view, transitions** | SS-01 to SS-17, SR-01 to SR-10, T-01 to T-10 | `adk-app/src/show/`, `adk-core/src/transition.rs`, `adk-core/src/pptx/transition.rs`, `adk-app/src/ribbon/{slideshow,transitions}.rs`, `adk-app/src/dialogs/setup_show.rs` |
| WP5 | **Pictures and Picture Format** | I-05, I-07, I-08, I-10, PF-01 to PF-11, FF-15, FF-16 | `adk-core/src/picture.rs`, `adk-core/src/pptx/picture.rs`, `adk-render/src/image.rs`, `adk-render/src/emf.rs`, `adk-app/src/ribbon/picture_format.rs`, `adk-app/src/dialogs/photo_album.rs` |
| WP6 | **Views and organisation** | V-01 to V-05, V-09 to V-17, H-20 to H-22, CE-11 to CE-14 | `adk-app/src/views/{sorter,outline,notes_page,reading}.rs`, `adk-app/src/panes/{thumbs,notes}.rs`, `adk-core/src/sections.rs`, `adk-app/src/ribbon/view.rs` |
| WP7 | **Tables** | I-02 to I-04, TB-01 to TB-10 | `adk-core/src/table.rs`, `adk-core/src/pptx/table.rs`, `adk-render/src/table.rs`, `adk-app/src/canvas/table.rs`, `adk-app/src/ribbon/table.rs` |
| WP8 | **Backstage, print, export, other formats** | F-01 to F-48, FF-05 to FF-14, FF-17 to FF-19 | `adk-app/src/backstage/`, `adk-render/src/pdf.rs`, `adk-render/src/raster.rs` export side, `adk-core/src/{odp,ppt,potx}.rs`, `adk-core/tests/corpus/` |
| WP9 | **Animations** | A-01 to A-18 | `adk-core/src/timing.rs`, `adk-core/src/pptx/timing.rs`, `adk-app/src/show/timeline.rs` (effects side), `adk-app/src/panes/anim.rs`, `adk-app/src/ribbon/animations.rs`, `adk-app/src/dialogs/effect_options.rs` |
| WP10 | **Charts and SmartArt** | I-12 to I-14, CH-01 to CH-08, SA-01 to SA-05 | `adk-core/src/{chart,diagram}.rs`, `adk-core/src/pptx/{chart,diagram}.rs`, `adk-render/src/{chart,diagram}.rs`, `adk-app/src/ribbon/{chart,smartart}.rs`, `adk-app/src/dialogs/chart_data.rs` |
| WP11 | **Review and collaboration** | RV-01 to RV-12, H-80 to H-83, F-15 | `adk-core/src/{comments,search,spelling}.rs`, `adk-app/src/panes/comments.rs`, `adk-app/src/ribbon/review.rs`, `adk-app/src/dialogs/find.rs`, collab wiring in `adk-app/src/collab.rs` |
| WP12 | **Media and Insert extras** | I-15 to I-20, I-22 to I-31, M-01 to M-09, R-01 to R-05, DR-01 to DR-08, F-29 | `adk-core/src/{media,fields,links,ink}.rs`, `adk-app/src/media/`, `adk-app/src/ribbon/{insert_extra,draw,record}.rs`, `adk-render/src/video.rs` (export via ffmpeg-sidecar) |

Why this order:

1. WP1 to WP3 decide whether a person's existing deck **looks right**. If text
   wraps differently or theme colours are wrong, nothing else matters.
2. WP4 is why people open PowerPoint at all: to present.
3. WP5 to WP7 are the next most common content (pictures, then tables) and
   the views people use to reorder a deck.
4. WP8 is how decks leave the app: PDF, print, handouts.
5. WP9 to WP12 are richer content. Animations, charts and media are used in
   fewer decks, and each is a large engine of its own.

### 3.3 Rules that keep packages from colliding

- **One owner per file.** The table above is the ownership list. A package
  that needs a change in another package's file asks for it in that
  package's handoff notes, as Open Docs does.
- **The scaffold creates every owned file** as an empty module with a
  `//! Owned by WPn` header. No package edits `lib.rs` or `main.rs` to add a
  module.
- **No shared enums for open sets.** Dialogs are `AnyView`s registered by the
  package that owns them, not variants of one `Dialog` enum. Ribbon tabs are
  registered the same way.
- **Actions** are the one closed enum, because keymaps are data. The scaffold
  writes the full `Action` list from the parity rows up front. Each variant
  routes to a function in the owning package's module that does nothing
  until that package lands.
- **The model types are frozen after the scaffold.** A package that needs a
  new field adds it in its own module (`adk-core/src/<area>.rs`), and the
  shared struct holds it as one field the scaffold already declared
  (`Option<AreaExtras>`).
- **Every reader keeps what it does not model.** No package may write a
  slide back without its raw XML.
- **Each package also owns its MCP tool file** in `adk-app/src/mcp/` (table
  in 2.8). A feature is not done until its tools exist and call the same
  `AppState` method as the ribbon.

### 3.4 Phase 3: hardening (after the packages)

- Round-trip corpus of at least 50 decks in `adk-core/tests/corpus/`,
  checked on every change: open, save, reopen, compare.
- Visual regression: render every corpus slide to PNG and compare with a
  reference image exported from PowerPoint, with a tolerance.
- Performance: a 300-slide deck opens in under 2 seconds and scrolls the
  thumbnail pane at display refresh rate.

---

## 4. Risks

| # | Risk | Why it is hard | Mitigation |
|---|---|---|---|
| R1 | **Text layout does not match PowerPoint** | PowerPoint uses its own line breaker and DirectWrite metrics. A one-word difference at a line end moves every following line and breaks a designed slide. Autofit (`fontScale`, `lnSpcReduction`) is computed by PowerPoint and only stored as a result | Trust stored autofit values on open and recompute only after the user edits that text body. Match PowerPoint's line height rule (single spacing is about 1.2 times the font size, from the font's ascent and descent). Visual regression corpus (3.4). Accept small differences; never reflow a slide the user did not touch |
| R2 | **Two text shapers** | parley lays out; gpui shapes again when it paints with `shape_line`. If the two disagree, the caret and the glyphs drift | Scaffold spike: paint glyph ids from parley with `window.paint_glyph`, matching the gpui font by family and file. Fall back to `shape_line` per run (what Docs `preview.rs` does) only if the spike fails |
| R3 | **Font metrics and missing fonts** | Decks name fonts the machine does not have (Calibri, Aptos, Segoe). Substitutes have other widths, so text overflows boxes | Shell `fonts.rs` substitution table, with metric-compatible fonts first (Carlito for Calibri, Caladea for Cambria, Liberation for Arial and Times). Show a "fonts substituted" notice. Read and write `p:embeddedFontLst` (TX-18) |
| R4 | **EMU units and rounding** | EMU is an integer grid of 914400 per inch. Converting to pixels and back while dragging drifts sizes by one EMU and makes a save look changed | Keep the model in `Emu(i64)` only. Convert in one function. Store a drag as a delta in EMU from the start position, not pixel steps. Unit tests for round trips |
| R5 | **Theme colour inheritance** | A colour may be `schemeClr accent1` with `lumMod 75000`, mapped through the master `clrMap`, overridden by a layout `clrMapOvr`, and taken from a style matrix by `idx`. One wrong step and a whole deck has the wrong colours | One `resolve/colour.rs` with exhaustive unit tests built from the ECMA examples. Never store a resolved colour back into the model unless the user picked it |
| R6 | **Placeholder inheritance** | Matching by `type` and `idx`, with odd cases (no idx, body versus obj, layouts with duplicate idx) | Follow the ECMA matching order; log every unmatched placeholder; corpus tests |
| R7 | **Animation timing** | The `p:timing` tree nests `par`, `seq` and `excl` with conditions and triggers. Timing must follow the wall clock, not the frame count, or a slow frame stretches the animation | Evaluate the tree as a pure function of elapsed time in `adk-core::timing`, tested without a window. The show asks gpui for the next frame and samples the clock each frame. Unknown effects fall back to Appear, logged |
| R8 | **Transitions in gpui** | gpui has no render-to-texture and no 3D transform. Cube, Gallery, Vortex and similar need both | Three tiers. Tier 1 with clips, offsets and opacity in gpui (Fade, Push, Wipe, Split, Reveal, Cover, Uncover, Cut). Tier 2 with tiny-skia frames of both slides and a CPU warp. Tier 3 falls back to Fade, and says so in the transition gallery |
| R9 | **Video playback in gpui** | gpui has no video element. Uploading a new image every frame is expensive. GStreamer is a large system dependency on Windows and macOS | Ship the poster frame and "play in system player" first. Then GStreamer behind the `video` feature: decode on a thread to RGBA frames, swap one `RenderImage`, measure at 1080p. Audio via rodio and symphonia has no system dependency |
| R10 | **Preset geometry source** | The 187 presets are defined in an ECMA-376 annex. Licence terms for shipping that XML need checking | Check the licence first. If needed, commit only generated Rust tables, with a note on the source |
| R11 | **Shell API churn** | Deck is built while the shell is new, and Docs and Project migrate later | Pin the shell by `rev`. Treat shell changes as their own merge requests with a changelog |
| R12 | **Old formats** | `.ppt` binary and EMF / WMF pictures have no Rust crate | Read-only `.ppt` and an EMF subset in WP8 and WP5. Optional LibreOffice headless conversion when installed |
| R13 | **MCP is a local remote-control port** | Any local process that reads the token file can edit the open deck. A tool that takes a path can be pointed at files the user never chose | Bind 127.0.0.1 only. 0600 token file, rotated each start. Consent dialog per client. Export paths limited to folders the user picked. Rate limit tool calls. Every edit is undoable and visible |
