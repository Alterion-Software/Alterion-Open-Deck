//! A slide drawn as SVG.
//!
//! This is the one place that decides how a slide looks. The editor's canvas,
//! the thumbnails, the slide show, the PDF and every exported picture are
//! drawn from what this writes, so a slide cannot look one way in one of them
//! and another way in the next.
//!
//! Coordinates are the slide's own EMU: the view box is the slide size, and
//! the pixel size is whatever the caller wants it drawn at.

use std::fmt::Write as _;

use adk_core::geometry::{self, Segment};
use adk_core::master::Background;
use adk_core::pptx::package::{Rels, resolve as resolve_target};
use adk_core::presentation::{Presentation, Slide};
use adk_core::shape::{Fill, Frame, FrameKind, Geometry, Line, Shape, ShapeStyle, Xfrm};
use adk_core::text::{Anchor, Autofit, TextBody};
use adk_core::theme::{Colour, StyleFill};
use adk_core::xml::{Element, local};

use crate::colour::Rgba;
use crate::layout::{self, Frame as TextFrame, Laid, PT};
use crate::resolve::{self, Context, Level};

/// How a slide is to be drawn.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The pixel size; `None` draws at one pixel per point.
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// The editor: empty placeholders show their prompts and dashed edges.
    pub editing: bool,
    /// A shape whose text is being typed into, drawn without its text.
    pub hide_text_of: Option<u32>,
    /// Skip pictures, for a quick thumbnail.
    pub no_pictures: bool,
    /// Slide shapes not to draw: the animated ones, which the show draws
    /// on their own.
    pub hide: Vec<u32>,
}

/// One drawable thing in the order it is painted, with where it is, for
/// hit testing and selection in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: u32,
    pub xfrm: Xfrm,
    /// Whether it has text that can be typed into.
    pub text: bool,
}

struct Writer<'a> {
    ctx: Context<'a>,
    out: String,
    defs: String,
    next_def: usize,
    opts: &'a Options,
    slide_number: usize,
    /// The part whose shapes are being drawn and its relationships, for a
    /// picture fill.
    owner: (String, Rels),
}

fn f(v: f64) -> String {
    if v.fract().abs() < 1e-6 { format!("{}", v.round() as i64) } else { format!("{v:.1}") }
}

fn esc(text: &str) -> String {
    adk_core::xml::escape(text, true)
}

/// Base64, for pictures carried inside the markup.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// What a picture part is, for its data URI. `None` for formats nothing
/// here can draw (EMF, WMF, TIFF).
fn mime(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => return None,
    })
}

/// A paint: a colour, a gradient by id, or nothing.
enum Paint {
    None,
    Colour(Rgba),
    Def(String),
}

impl Paint {
    fn attr(&self, name: &str) -> String {
        match self {
            Paint::None => format!(r#" {name}="none""#),
            Paint::Colour(c) if c.a < 0.999 => format!(r#" {name}="{}" {name}-opacity="{:.3}""#, c.hex(), c.a),
            Paint::Colour(c) => format!(r#" {name}="{}""#, c.hex()),
            Paint::Def(id) => format!(r#" {name}="url(#{id})""#),
        }
    }
}

/// The outline of a shape, worked out.
struct Stroke {
    paint: Paint,
    width: f64,
    dash: Option<String>,
    head: Option<String>,
    tail: Option<String>,
}

impl<'a> Writer<'a> {
    fn palette(&self) -> crate::colour::Palette<'_> {
        self.ctx.palette()
    }

    fn colour(&self, colour: &Colour, placeholder: Option<Rgba>) -> Rgba {
        self.palette().resolve(colour, placeholder)
    }

    fn def_id(&mut self) -> String {
        self.next_def += 1;
        format!("d{}", self.next_def)
    }

    /// `a:gradFill` as an SVG gradient.
    fn gradient(&mut self, e: &Element, placeholder: Option<Rgba>) -> Paint {
        let mut stops: Vec<(f64, Rgba)> = e
            .find(&["gsLst"])
            .into_iter()
            .flat_map(|l| l.children_named("gs"))
            .filter_map(|gs| {
                let pos = gs.attr_i64("pos").unwrap_or(0) as f64 / 100_000.0;
                adk_core::pptx::theme::colour_in(gs).map(|c| (pos, self.colour(&c, placeholder)))
            })
            .collect();
        if stops.is_empty() {
            return Paint::None;
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let id = self.def_id();
        let stop_markup: String = stops
            .iter()
            .map(|(pos, c)| format!(r#"<stop offset="{:.3}" stop-color="{}" stop-opacity="{:.3}"/>"#, pos, c.hex(), c.a))
            .collect();
        if let Some(path) = e.child("path") {
            let _ = path;
            let _ = write!(self.defs, r#"<radialGradient id="{id}" cx="0.5" cy="0.5" r="0.7">{stop_markup}</radialGradient>"#);
        } else {
            let angle = e.child("lin").and_then(|l| l.attr_i64("ang")).unwrap_or(0) as f64 / 60_000.0;
            let rad = angle.to_radians();
            let (dx, dy) = (rad.cos() * 0.5, rad.sin() * 0.5);
            let _ = write!(
                self.defs,
                r#"<linearGradient id="{id}" x1="{:.3}" y1="{:.3}" x2="{:.3}" y2="{:.3}">{stop_markup}</linearGradient>"#,
                0.5 - dx,
                0.5 - dy,
                0.5 + dx,
                0.5 + dy
            );
        }
        Paint::Def(id)
    }

    /// A shape's `a:effectLst` (outer shadow, glow, soft edges) as an SVG
    /// filter, by id. `None` when it names nothing drawn.
    fn effects(&mut self, list: &Element) -> Option<String> {
        let mut parts = String::new();
        let mut merge = Vec::new();
        if let Some(glow) = list.child("glow") {
            let r = glow.attr_i64("rad").unwrap_or(63_500) as f64;
            let c = adk_core::pptx::theme::colour_in(glow).map_or(Rgba { r: 255, g: 192, b: 0, a: 0.6 }, |c| self.colour(&c, None));
            let _ = write!(
                parts,
                r#"<feMorphology in="SourceAlpha" operator="dilate" radius="{}" result="gd"/><feGaussianBlur in="gd" stdDeviation="{}" result="gb"/><feFlood flood-color="{}" flood-opacity="{:.3}"/><feComposite in2="gb" operator="in" result="glow"/>"#,
                f(r / 3.0),
                f(r / 3.0),
                c.hex(),
                c.a
            );
            merge.push("glow");
        }
        if let Some(sh) = list.child("outerShdw") {
            let dist = sh.attr_i64("dist").unwrap_or(38_100) as f64;
            let dir = (sh.attr_i64("dir").unwrap_or(2_700_000) as f64 / 60_000.0).to_radians();
            let blur = sh.attr_i64("blurRad").unwrap_or(38_100) as f64;
            let c = adk_core::pptx::theme::colour_in(sh).map_or(Rgba { r: 0, g: 0, b: 0, a: 0.4 }, |c| self.colour(&c, None));
            let _ = write!(
                parts,
                r#"<feGaussianBlur in="SourceAlpha" stdDeviation="{}" result="sb"/><feOffset in="sb" dx="{}" dy="{}" result="so"/><feFlood flood-color="{}" flood-opacity="{:.3}"/><feComposite in2="so" operator="in" result="shadow"/>"#,
                f(blur / 2.0),
                f(dist * dir.cos()),
                f(dist * dir.sin()),
                c.hex(),
                c.a
            );
            merge.push("shadow");
        }
        let soft = list.child("softEdge").and_then(|e| e.attr_i64("rad")).map(|r| r as f64);
        if merge.is_empty() && soft.is_none() {
            return None;
        }
        let source = match soft {
            Some(r) => {
                let _ = write!(
                    parts,
                    r#"<feGaussianBlur in="SourceAlpha" stdDeviation="{}" result="ea"/><feComposite in="SourceGraphic" in2="ea" operator="in" result="soft"/>"#,
                    f(r / 2.0)
                );
                "soft"
            }
            None => "SourceGraphic",
        };
        let nodes: String = merge.iter().chain(std::iter::once(&source)).map(|n| format!(r#"<feMergeNode in="{n}"/>"#)).collect();
        let id = self.def_id();
        let _ = write!(self.defs, r#"<filter id="{id}" x="-50%" y="-50%" width="200%" height="200%">{parts}<feMerge>{nodes}</feMerge></filter>"#);
        Some(id)
    }

    /// A picture fill, stretched over the shape's box.
    fn picture_fill(&mut self, e: &Element) -> Option<Paint> {
        let embed = e.child("blip").and_then(|b| b.attr("r:embed"))?;
        let rel = self.owner.1.get(embed).filter(|r| !r.external)?;
        let part = resolve_target(&self.owner.0, &rel.target);
        let bytes = self.ctx.pres.package.get(&part)?;
        let mime = mime(&part)?;
        let id = self.def_id();
        let _ = write!(
            self.defs,
            r#"<pattern id="{id}" patternContentUnits="objectBoundingBox" width="1" height="1"><image x="0" y="0" width="1" height="1" preserveAspectRatio="none" href="data:{mime};base64,{}"/></pattern>"#,
            base64(bytes)
        );
        Some(Paint::Def(id))
    }

    /// A fill element (`a:solidFill`, `a:gradFill` and the rest) as a paint.
    fn fill_element(&mut self, e: &Element, placeholder: Option<Rgba>) -> Option<Paint> {
        Some(match local(&e.name) {
            "noFill" => Paint::None,
            "solidFill" => adk_core::pptx::theme::colour_in(e).map_or(Paint::None, |c| Paint::Colour(self.colour(&c, placeholder))),
            "gradFill" => self.gradient(e, placeholder),
            "pattFill" => e
                .child("fgClr")
                .and_then(adk_core::pptx::theme::colour_in)
                .map_or(Paint::None, |c| Paint::Colour(self.colour(&c, placeholder))),
            "blipFill" => self.picture_fill(e).unwrap_or(Paint::Colour(Rgba { r: 200, g: 200, b: 200, a: 1.0 })),
            "grpFill" => return None,
            _ => return None,
        })
    }

    fn fill(&mut self, fill: &Fill, placeholder: Option<Rgba>) -> Paint {
        match fill {
            Fill::None => Paint::None,
            Fill::Solid(c) => Paint::Colour(self.colour(c, placeholder)),
            Fill::Other(e) => self.fill_element(e, placeholder).unwrap_or(Paint::None),
        }
    }

    fn style_fill(&mut self, list: &[StyleFill], index: usize, colour: Option<Rgba>) -> Paint {
        match list.get(index) {
            Some(StyleFill::Solid(Some(c))) => Paint::Colour(self.colour(c, colour)),
            Some(StyleFill::NoFill) => Paint::None,
            Some(_) => colour.map_or(Paint::None, Paint::Colour),
            None => colour.map_or(Paint::None, Paint::Colour),
        }
    }

    /// A shape's fill: its own, an ancestor's, or its style's.
    fn shape_fill(&mut self, own: Option<&Fill>, ancestors: &[&Shape], style: Option<&ShapeStyle>) -> Paint {
        if let Some(fill) = own {
            return self.fill(fill, None);
        }
        for a in ancestors {
            if let Shape::Sp(sp) = a
                && let Some(fill) = &sp.props.fill
            {
                return self.fill(fill, None);
            }
        }
        if let Some(style) = style
            && style.fill.idx > 0
        {
            let colour = style.fill.colour.as_ref().map(|c| self.colour(c, None));
            let idx = style.fill.idx as usize;
            return if idx >= 1001 {
                let list = self.ctx.theme.background_fills.clone();
                self.style_fill(&list, idx - 1001, colour)
            } else {
                let list = self.ctx.theme.fill_styles.clone();
                self.style_fill(&list, idx - 1, colour)
            };
        }
        Paint::None
    }

    fn shape_line(&mut self, own: Option<&Line>, ancestors: &[&Shape], style: Option<&ShapeStyle>) -> Stroke {
        let none = Stroke { paint: Paint::None, width: 0.0, dash: None, head: None, tail: None };
        let line = own.or_else(|| {
            ancestors.iter().find_map(|a| match a {
                Shape::Sp(sp) => sp.props.line.as_ref(),
                _ => None,
            })
        });
        let style_colour = style.and_then(|s| s.line.colour.as_ref()).map(|c| self.colour(c, None));
        let style_width = style
            .filter(|s| s.line.idx > 0)
            .and_then(|s| self.ctx.theme.line_widths.get(s.line.idx as usize - 1).copied())
            .map(|w| w as f64);
        let Some(line) = line else {
            return match (style.filter(|s| s.line.idx > 0), style_colour) {
                (Some(_), Some(c)) => Stroke { paint: Paint::Colour(c), width: style_width.unwrap_or(12_700.0), ..none },
                _ => none,
            };
        };
        let paint = match &line.fill {
            Some(fill) => self.fill(fill, style_colour),
            None => match style_colour {
                Some(c) if style.is_some_and(|s| s.line.idx > 0) => Paint::Colour(c),
                _ => {
                    // A line with a width and no fill of its own draws in
                    // the theme's text colour only when the style says so;
                    // otherwise there is no line.
                    Paint::None
                }
            },
        };
        let width = line.width.map(|w| w.0 as f64).or(style_width).unwrap_or(9_525.0);
        let xml = line.xml.as_ref();
        let dash = xml.and_then(|x| x.child("prstDash")).and_then(|d| d.attr("val")).and_then(|v| {
            let w = width.max(1.0);
            Some(match v {
                "dash" | "sysDash" => format!("{} {}", f(w * 4.0), f(w * 3.0)),
                "dot" | "sysDot" => format!("{} {}", f(w), f(w * 2.0)),
                "dashDot" | "sysDashDot" => format!("{} {} {} {}", f(w * 4.0), f(w * 3.0), f(w), f(w * 3.0)),
                "lgDash" => format!("{} {}", f(w * 8.0), f(w * 3.0)),
                "lgDashDot" | "lgDashDotDot" | "sysDashDotDot" => format!("{} {} {} {}", f(w * 8.0), f(w * 3.0), f(w), f(w * 3.0)),
                _ => return None,
            })
        });
        let end = |name: &str| {
            xml.and_then(|x| x.child(name)).and_then(|e| e.attr("type")).filter(|t| *t != "none").map(String::from)
        };
        Stroke { paint, width, dash, head: end("headEnd"), tail: end("tailEnd") }
    }

    fn marker(&mut self, colour: &Paint, kind: &str) -> Option<String> {
        let Paint::Colour(c) = colour else { return None };
        let id = self.def_id();
        let shape = match kind {
            "oval" => r#"<circle cx="5" cy="5" r="4"/>"#,
            "diamond" => r#"<path d="M5 0 L10 5 L5 10 L0 5 Z"/>"#,
            "stealth" => r#"<path d="M0 0 L10 5 L0 10 L3 5 Z"/>"#,
            _ => r#"<path d="M0 0 L10 5 L0 10 Z"/>"#,
        };
        let _ = write!(
            self.defs,
            r#"<marker id="{id}" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="4" markerHeight="4" orient="auto-start-reverse"><g fill="{}">{shape}</g></marker>"#,
            c.hex()
        );
        Some(id)
    }

    /// The transform that places a box: rotation about its centre, flips.
    fn transform(x: &Xfrm) -> String {
        let (cx, cy) = (x.off.x.0 as f64 + x.ext.cx.0 as f64 / 2.0, x.off.y.0 as f64 + x.ext.cy.0 as f64 / 2.0);
        let mut t = String::new();
        if x.rot.0 != 0 {
            let _ = write!(t, "rotate({:.3} {} {})", f64::from(x.rot.0) / 60_000.0, f(cx), f(cy));
        }
        if x.flip_h || x.flip_v {
            let _ = write!(
                t,
                " translate({} {}) scale({} {}) translate({} {})",
                f(cx),
                f(cy),
                if x.flip_h { -1 } else { 1 },
                if x.flip_v { -1 } else { 1 },
                f(-cx),
                f(-cy)
            );
        }
        t
    }

    fn path_data(paths: &[geometry::Path], x0: f64, y0: f64, want_fill: Option<bool>) -> String {
        let mut d = String::new();
        for p in paths {
            if let Some(fill) = want_fill
                && (if fill { !p.fill } else { !p.stroke })
            {
                continue;
            }
            for s in &p.segments {
                let _ = match s {
                    Segment::Move(a) => write!(d, "M{} {}", f(x0 + a.x), f(y0 + a.y)),
                    Segment::Line(a) => write!(d, "L{} {}", f(x0 + a.x), f(y0 + a.y)),
                    Segment::Cubic(a, b, c) => write!(
                        d,
                        "C{} {} {} {} {} {}",
                        f(x0 + a.x),
                        f(y0 + a.y),
                        f(x0 + b.x),
                        f(y0 + b.y),
                        f(x0 + c.x),
                        f(y0 + c.y)
                    ),
                    Segment::Close => write!(d, "Z"),
                };
            }
        }
        d
    }

    /// Draw a tree of shapes from a page whose relationships are `rels`.
    fn tree(&mut self, tree: &[Shape], level: Level<'a>, owner: (&str, &Rels), placed: &mut Vec<Placed>, map: Option<&dyn Fn(Xfrm) -> Xfrm>) {
        if self.owner.0 != owner.0 {
            self.owner = (owner.0.to_string(), owner.1.clone());
        }
        for shape in tree {
            self.shape(shape, level, owner, placed, map);
        }
    }

    fn shape(&mut self, shape: &Shape, level: Level<'a>, owner: (&str, &Rels), placed: &mut Vec<Placed>, map: Option<&dyn Fn(Xfrm) -> Xfrm>) {
        if shape.nv().is_some_and(|nv| nv.hidden) {
            return;
        }
        if matches!(level, Level::Slide(_)) && shape.id().is_some_and(|id| self.opts.hide.contains(&id)) {
            return;
        }
        let ancestors = resolve::ancestors(&self.ctx, level, shape);
        let Some(mut xfrm) = resolve::xfrm(shape, &ancestors) else {
            if let Shape::Group(g) = shape {
                self.tree(&g.children, level, owner, placed, map);
            }
            return;
        };
        if let Some(map) = map {
            xfrm = map(xfrm);
        }
        let top_level = map.is_none() && matches!(level, Level::Slide(_));
        if top_level && let Some(id) = shape.id() {
            placed.push(Placed { id, xfrm, text: matches!(shape, Shape::Sp(_)) });
        }
        match shape {
            Shape::Sp(sp) | Shape::Connector(sp) => self.sp(sp, shape, &ancestors, xfrm, level),
            Shape::Pic(pic) => {
                let t = Self::transform(&xfrm);
                let _ = write!(self.out, r#"<g transform="{t}">"#);
                if !self.opts.no_pictures {
                    self.picture(pic.embed.as_deref(), pic.extras.map(|e| e.crop), xfrm, owner);
                }
                // A picture's own outline.
                let stroke = self.shape_line(pic.props.line.as_ref(), &[], None);
                if !matches!(stroke.paint, Paint::None) {
                    let (x, y, w, h) = (xfrm.off.x.0 as f64, xfrm.off.y.0 as f64, xfrm.ext.cx.0 as f64, xfrm.ext.cy.0 as f64);
                    let _ = write!(
                        self.out,
                        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none"{} stroke-width="{}"/>"#,
                        f(x),
                        f(y),
                        f(w),
                        f(h),
                        stroke.paint.attr("stroke"),
                        f(stroke.width)
                    );
                }
                self.out.push_str("</g>");
            }
            Shape::Group(group) => {
                let child = group.props.xfrm.and_then(|x| x.child);
                let outer = xfrm;
                let t = Self::transform(&Xfrm { flip_h: false, flip_v: false, ..outer });
                let _ = write!(self.out, r#"<g transform="{t}">"#);
                match child {
                    Some((ch_off, ch_ext)) => {
                        let sx = if ch_ext.cx.0 != 0 { outer.ext.cx.0 as f64 / ch_ext.cx.0 as f64 } else { 1.0 };
                        let sy = if ch_ext.cy.0 != 0 { outer.ext.cy.0 as f64 / ch_ext.cy.0 as f64 } else { 1.0 };
                        let mapper = move |x: Xfrm| Xfrm {
                            off: adk_core::units::Point {
                                x: adk_core::units::Emu(outer.off.x.0 + ((x.off.x.0 - ch_off.x.0) as f64 * sx) as i64),
                                y: adk_core::units::Emu(outer.off.y.0 + ((x.off.y.0 - ch_off.y.0) as f64 * sy) as i64),
                            },
                            ext: adk_core::units::Size {
                                cx: adk_core::units::Emu((x.ext.cx.0 as f64 * sx) as i64),
                                cy: adk_core::units::Emu((x.ext.cy.0 as f64 * sy) as i64),
                            },
                            ..x
                        };
                        let composed = |x: Xfrm| match map {
                            Some(m) => m(mapper(x)),
                            None => mapper(x),
                        };
                        // The parent map is already applied to `outer`.
                        let only = |x: Xfrm| mapper(x);
                        let _ = composed;
                        self.tree(&group.children, level, owner, placed, Some(&only));
                    }
                    None => self.tree(&group.children, level, owner, placed, None),
                }
                self.out.push_str("</g>");
            }
            Shape::Frame(frame) => self.frame(frame, xfrm),
            Shape::Other(_) => {}
        }
    }

    fn sp(&mut self, sp: &adk_core::shape::Sp, shape: &Shape, ancestors: &[&Shape], xfrm: Xfrm, level: Level<'a>) {
        let (x, y, w, h) = (xfrm.off.x.0 as f64, xfrm.off.y.0 as f64, xfrm.ext.cx.0 as f64, xfrm.ext.cy.0 as f64);
        let geometry = sp.props.geometry.clone().or_else(|| {
            ancestors.iter().find_map(|a| match a {
                Shape::Sp(s) => s.props.geometry.clone(),
                _ => None,
            })
        });
        let geometry = geometry.unwrap_or_else(|| Geometry::preset("rect"));
        let outline = geometry::outline(&geometry, w.max(1.0), h.max(1.0)).ok();
        let style = sp.style.as_ref().or_else(|| {
            ancestors.iter().find_map(|a| match a {
                Shape::Sp(s) => s.style.as_ref(),
                _ => None,
            })
        });
        let fill = self.shape_fill(sp.props.fill.as_ref(), ancestors, style);
        let stroke = self.shape_line(sp.props.line.as_ref(), ancestors, style);
        let t = Self::transform(&xfrm);
        let _ = write!(self.out, r#"<g transform="{t}">"#);
        let effect = sp.props.xml.as_ref().and_then(|e| e.child("effectLst")).and_then(|l| self.effects(l));
        if let Some(id) = &effect {
            let _ = write!(self.out, r#"<g filter="url(#{id})">"#);
        }
        if let Some(outline) = &outline {
            let filled = Self::path_data(&outline.paths, x, y, Some(true));
            if !filled.is_empty() && !matches!(fill, Paint::None) {
                let _ = write!(self.out, r#"<path d="{filled}"{} stroke="none"/>"#, fill.attr("fill"));
            }
            if !matches!(stroke.paint, Paint::None) && stroke.width > 0.0 {
                let stroked = Self::path_data(&outline.paths, x, y, Some(false));
                let dash = stroke.dash.as_ref().map(|d| format!(r#" stroke-dasharray="{d}""#)).unwrap_or_default();
                let head = stroke.head.clone().and_then(|k| self.marker(&stroke.paint, &k));
                let tail = stroke.tail.clone().and_then(|k| self.marker(&stroke.paint, &k));
                let markers = head.map(|m| format!(r#" marker-start="url(#{m})""#)).unwrap_or_default()
                    + &tail.map(|m| format!(r#" marker-end="url(#{m})""#)).unwrap_or_default();
                let _ = write!(
                    self.out,
                    r#"<path d="{stroked}" fill="none"{} stroke-width="{}" stroke-linejoin="round"{dash}{markers}/>"#,
                    stroke.paint.attr("stroke"),
                    f(stroke.width.max(3175.0))
                );
            }
        }
        if effect.is_some() {
            self.out.push_str("</g>");
        }
        // Text, which is not flipped with the shape.
        let text_rect = outline.as_ref().map(|o| o.text).unwrap_or(geometry::TextRect { l: 0.0, t: 0.0, r: w, b: h });
        let flip = Self::transform(&Xfrm { rot: adk_core::units::Angle(0), ..xfrm });
        if !flip.is_empty() {
            // Undo the flip for the text, keeping the rotation.
            self.out.push_str("</g>");
            let t = Self::transform(&Xfrm { flip_h: false, flip_v: false, ..xfrm });
            let _ = write!(self.out, r#"<g transform="{t}">"#);
        }
        let hidden = self.opts.hide_text_of.is_some() && self.opts.hide_text_of == shape.id() && matches!(level, Level::Slide(_));
        let body = sp.text.as_ref();
        let empty = body.is_none_or(TextBody::is_blank);
        let is_master_level = !matches!(level, Level::Slide(_));
        if !hidden {
            if let Some(body) = body.filter(|_| !empty) {
                self.text(body, shape, ancestors, (x + text_rect.l, y + text_rect.t, text_rect.r - text_rect.l, text_rect.b - text_rect.t), is_master_level, style);
            } else if self.opts.editing
                && matches!(level, Level::Slide(_))
                && let Some(ph) = shape.placeholder()
                && let Some(prompt) = resolve::prompt(ph)
            {
                let mut prompt_body = body.cloned().unwrap_or_else(TextBody::empty);
                prompt_body.set_plain_text(prompt);
                self.text(&prompt_body, shape, ancestors, (x + text_rect.l, y + text_rect.t, text_rect.r - text_rect.l, text_rect.b - text_rect.t), false, style);
            }
        }
        if self.opts.editing && matches!(level, Level::Slide(_)) && shape.placeholder().is_some() && empty {
            let _ = write!(
                self.out,
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#8c8c8c" stroke-width="9525" stroke-dasharray="38100 28575"/>"##,
                f(x),
                f(y),
                f(w),
                f(h)
            );
        }
        self.out.push_str("</g>");
    }

    /// Draw a text body in a rectangle (x, y, w, h), EMU.
    fn text(&mut self, body: &TextBody, shape: &Shape, ancestors: &[&Shape], rect: (f64, f64, f64, f64), master_level: bool, style: Option<&ShapeStyle>) {
        let props = resolve::body_props(shape, ancestors);
        // Text direction: rotated a quarter turn, laid out in the turned box.
        let turn = match props.vertical.as_deref() {
            Some("vert" | "eaVert" | "mongolianVert" | "wordArtVertRtl") => 90,
            Some("vert270") => 270,
            _ => 0,
        };
        let rect = if turn != 0 {
            let _ = match turn {
                90 => write!(self.out, r#"<g transform="translate({} {}) rotate(90)">"#, f(rect.0 + rect.2), f(rect.1)),
                _ => write!(self.out, r#"<g transform="translate({} {}) rotate(-90)">"#, f(rect.0), f(rect.1 + rect.3)),
            };
            (0.0, 0.0, rect.3, rect.2)
        } else {
            rect
        };
        let [l, t, r, _] = insets(&props);
        let (ox, oy) = (rect.0 + l, rect.1 + t);
        let body_xml = props.xml.as_ref();
        let columns = body_xml.and_then(|e| e.attr_i64("numCol")).unwrap_or(1).clamp(1, 16) as usize;
        if columns > 1 {
            // Columns: lay out at one column's width, then pour the lines into
            // the columns, each as tall as the box.
            let gap = body_xml.and_then(|e| e.attr_i64("spcCol")).unwrap_or(0) as f64;
            let inner = (rect.2 - l - r).max(PT);
            let width = ((inner - gap * (columns - 1) as f64) / columns as f64).max(PT);
            let laid = self.laid(body, shape, ancestors, (rect.0, rect.1, width + l + r, rect.3), master_level, style);
            let height = (rect.3 - t - insets(&props)[3]).max(PT);
            let mut column = 0usize;
            let mut start = 0.0;
            let mut parts: Vec<Laid> = vec![Laid { offset: 0.0, ..Laid::default() }];
            for line in &laid.lines {
                if line.top + line.height - start > height + 1.0 && column + 1 < columns && !parts[column].lines.is_empty() {
                    column += 1;
                    start = line.top;
                    parts.push(Laid { offset: 0.0, ..Laid::default() });
                }
                let mut moved = line.clone();
                moved.top -= start;
                moved.baseline -= start;
                parts[column].lines.push(moved);
            }
            for (i, part) in parts.iter().enumerate() {
                self.draw_laid(part, ox + i as f64 * (width + gap), oy);
            }
        } else {
            let laid = self.laid(body, shape, ancestors, rect, master_level, style);
            self.draw_laid(&laid, ox, oy);
        }
        if turn != 0 {
            self.out.push_str("</g>");
        }
    }

    /// Lay out a shape's text as it is drawn, for the canvas's caret too.
    fn laid(&self, body: &TextBody, shape: &Shape, ancestors: &[&Shape], rect: (f64, f64, f64, f64), master_level: bool, style: Option<&ShapeStyle>) -> Laid {
        let props = resolve::body_props(shape, ancestors);
        let [l, t, r, b] = insets(&props);
        let chain = resolve::list_chain(&self.ctx, shape, ancestors, master_level);
        let (font_scale, line_reduction) = match props.autofit {
            Some(Autofit::Shrink { font_scale, line_reduction }) => (
                font_scale.map_or(1.0, |p| f64::from(p.0) / 100_000.0),
                line_reduction.map_or(0.0, |p| f64::from(p.0) / 100_000.0),
            ),
            _ => (1.0, 0.0),
        };
        let palette = self.palette();
        let default_colour = style
            .and_then(|s| s.font.1.as_ref())
            .map(|c| palette.resolve(c, None))
            .unwrap_or_else(|| palette.resolve(&Colour::scheme("tx1"), None));
        let typeface = |name: &str| self.ctx.typeface(name);
        let frame = TextFrame {
            width: (rect.2 - l - r).max(PT),
            height: (rect.3 - t - b).max(0.0),
            wrap: props.wrap.unwrap_or(true),
            anchor: props.anchor.unwrap_or(Anchor::Top),
            font_scale,
            line_reduction,
            chain: &chain,
            palette,
            typeface: &typeface,
            default_colour,
            slide_number: self.slide_number,
            link_colour: palette.resolve(&Colour::scheme("hlink"), None),
        };
        layout::lay_out(body, &frame)
    }

    fn draw_laid(&mut self, laid: &Laid, ox: f64, oy: f64) {
        for line in &laid.lines {
            let base = oy + laid.offset + line.baseline;
            for p in &line.pieces {
                if p.text.trim().is_empty() {
                    continue;
                }
                let x = ox + p.x;
                if let Some(hl) = p.highlight {
                    let _ = write!(
                        self.out,
                        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#,
                        f(x),
                        f(oy + laid.offset + line.top),
                        f(p.width),
                        f(line.height),
                        hl.hex()
                    );
                }
                let mut deco = Vec::new();
                if p.underline {
                    deco.push("underline");
                }
                if p.strike {
                    deco.push("line-through");
                }
                let opacity = if p.colour.a < 0.999 { format!(r#" fill-opacity="{:.3}""#, p.colour.a) } else { String::new() };
                let spacing = if p.spacing.abs() > 0.5 { format!(r#" letter-spacing="{}""#, f(p.spacing)) } else { String::new() };
                let weight = if p.bold { r#" font-weight="bold""# } else { "" };
                let style = if p.italic { r#" font-style="italic""# } else { "" };
                let shown = esc(p.text.trim_end_matches(['\n', '\r']));
                if p.shadow {
                    let d = (p.size * 0.06).max(PT * 0.5);
                    let _ = write!(
                        self.out,
                        r##"<text x="{}" y="{}" font-family="{}" font-size="{}"{weight}{style}{spacing} fill="#000000" fill-opacity="0.35" xml:space="preserve">{shown}</text>"##,
                        f(x + d),
                        f(base - p.shift + d),
                        esc(&p.family),
                        f(p.size),
                    );
                }
                let _ = write!(
                    self.out,
                    r#"<text x="{}" y="{}" font-family="{}" font-size="{}"{weight}{style}{spacing} fill="{}"{opacity}{} xml:space="preserve">{shown}</text>"#,
                    f(x),
                    f(base - p.shift),
                    esc(&p.family),
                    f(p.size),
                    p.colour.hex(),
                    if deco.is_empty() { String::new() } else { format!(r#" text-decoration="{}""#, deco.join(" ")) },
                );
            }
        }
    }

    fn picture(&mut self, embed: Option<&str>, crop: Option<[adk_core::units::Pct; 4]>, xfrm: Xfrm, owner: (&str, &Rels)) {
        let (x, y, w, h) = (xfrm.off.x.0 as f64, xfrm.off.y.0 as f64, xfrm.ext.cx.0 as f64, xfrm.ext.cy.0 as f64);
        let data = embed.and_then(|id| owner.1.get(id)).filter(|rel| !rel.external).and_then(|rel| {
            let part = resolve_target(owner.0, &rel.target);
            let bytes = self.ctx.pres.package.get(&part)?;
            Some((mime(&part), bytes))
        });
        match data {
            Some((Some(mime), bytes)) => {
                let [cl, ct, cr, cb] = crop.map_or([0.0; 4], |c| c.map(|p| f64::from(p.0) / 100_000.0));
                let full_w = w / (1.0 - cl - cr).max(0.01);
                let full_h = h / (1.0 - ct - cb).max(0.01);
                let clip = self.def_id();
                let _ = write!(self.defs, r#"<clipPath id="{clip}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#, f(x), f(y), f(w), f(h));
                let _ = write!(
                    self.out,
                    r#"<image clip-path="url(#{clip})" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" href="data:{mime};base64,{}"/>"#,
                    f(x - cl * full_w),
                    f(y - ct * full_h),
                    f(full_w),
                    f(full_h),
                    base64(bytes)
                );
            }
            _ => {
                let _ = write!(
                    self.out,
                    r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#d9d9d9" stroke="#a6a6a6" stroke-width="9525"/>"##,
                    f(x),
                    f(y),
                    f(w),
                    f(h)
                );
            }
        }
    }

    fn frame(&mut self, frame: &Frame, xfrm: Xfrm) {
        let (x, y, w, h) = (xfrm.off.x.0 as f64, xfrm.off.y.0 as f64, xfrm.ext.cx.0 as f64, xfrm.ext.cy.0 as f64);
        match frame.kind {
            FrameKind::Table => self.table(frame, x, y),
            FrameKind::Chart if self.chart(frame, x, y, w, h) => {}
            kind => {
                let label = match kind {
                    FrameKind::Chart => "Chart",
                    FrameKind::Diagram => "SmartArt graphic",
                    FrameKind::Ole => "Embedded object",
                    _ => "Object",
                };
                let size = (h / 8.0).clamp(PT * 10.0, PT * 24.0);
                let _ = write!(
                    self.out,
                    r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#f2f2f2" stroke="#bfbfbf" stroke-width="9525"/><text x="{}" y="{}" font-family="{}" font-size="{}" fill="#7f7f7f" text-anchor="middle">{label}</text>"##,
                    f(x),
                    f(y),
                    f(w),
                    f(h),
                    f(x + w / 2.0),
                    f(y + h / 2.0 + size / 3.0),
                    esc(&crate::fonts::family("Liberation Sans")),
                    f(size)
                );
            }
        }
    }

    /// A chart, drawn from its part's caches: columns, bars, lines or a
    /// pie, with gridlines, category labels and a legend. False when the
    /// chart cannot be read, for the placeholder box instead.
    fn chart(&mut self, frame: &Frame, x: f64, y: f64, w: f64, h: f64) -> bool {
        use adk_core::chart::Kind;
        let Some(id) = find_descendant(&frame.xml, "chart").and_then(|c| c.attr("r:id")) else { return false };
        let Some(rel) = self.owner.1.get(id) else { return false };
        let part = resolve_target(&self.owner.0, &rel.target);
        let Some(chart) = self.ctx.pres.package.xml(&part).ok().and_then(|d| adk_core::chart::read(&d.root)) else { return false };
        let font = esc(&crate::fonts::family(&self.ctx.theme.minor_latin));
        let ink = self.colour(&Colour::scheme("tx1"), None).hex();
        let soft = self.colour(&Colour::scheme("tx1").with("lumMod", 50_000).with("lumOff", 50_000), None).hex();
        let grid = self.colour(&Colour::scheme("tx1").with("lumMod", 15_000).with("lumOff", 85_000), None).hex();
        let accents: Vec<String> = (1..=6).map(|i| self.colour(&Colour::scheme(&format!("accent{i}")), None).hex()).collect();
        let size = (h / 22.0).clamp(PT * 8.0, PT * 16.0);
        let mut top = y + size * 0.6;
        if let Some(title) = &chart.title {
            let _ = write!(self.out, r##"<text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{ink}" text-anchor="middle">{}</text>"##, f(x + w / 2.0), f(top + size * 1.3), f(size * 1.5), esc(title));
            top += size * 2.2;
        }
        // The legend along the bottom.
        let names: Vec<String> = if chart.kind == Kind::Pie { chart.categories.clone() } else { chart.series.iter().map(|(n, _)| n.clone()).collect() };
        let legend_y = y + h - size * 0.9;
        let slot = w / names.len().max(1) as f64;
        for (i, name) in names.iter().enumerate() {
            let lx = x + slot * i as f64 + slot / 2.0 - (name.chars().count() as f64 * size * 0.28);
            let _ = write!(self.out, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/><text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{soft}">{}</text>"##, f(lx - size * 1.1), f(legend_y - size * 0.7), f(size * 0.7), f(size * 0.7), accents[i % 6], f(lx), f(legend_y), f(size), esc(name));
        }
        let bottom = legend_y - size * 1.8;
        if chart.kind == Kind::Pie {
            let values = chart.series.first().map(|(_, v)| v.clone()).unwrap_or_default();
            let total: f64 = values.iter().filter(|v| **v > 0.0).sum();
            let r = ((bottom - top).min(w) / 2.0 - size * 0.5).max(PT);
            let (cx, cy) = (x + w / 2.0, (top + bottom) / 2.0);
            let mut angle = -std::f64::consts::FRAC_PI_2;
            for (i, v) in values.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                let sweep = v / total.max(f64::MIN_POSITIVE) * std::f64::consts::TAU;
                let (x1, y1) = (cx + r * angle.cos(), cy + r * angle.sin());
                let end = angle + sweep;
                let (x2, y2) = (cx + r * end.cos(), cy + r * end.sin());
                let large = i32::from(sweep > std::f64::consts::PI);
                if sweep >= std::f64::consts::TAU - 1e-9 {
                    let _ = write!(self.out, r##"<circle cx="{}" cy="{}" r="{}" fill="{}"/>"##, f(cx), f(cy), f(r), accents[i % 6]);
                } else {
                    let _ = write!(self.out, r##"<path d="M{} {} L{} {} A{} {} 0 {large} 1 {} {} Z" fill="{}" stroke="#ffffff" stroke-width="{}"/>"##, f(cx), f(cy), f(x1), f(y1), f(r), f(r), f(x2), f(y2), accents[i % 6], f(PT));
                }
                angle = end;
            }
            return true;
        }
        let max = chart.series.iter().flat_map(|(_, v)| v.iter().copied()).fold(0.0f64, f64::max);
        let min = chart.series.iter().flat_map(|(_, v)| v.iter().copied()).fold(0.0f64, f64::min);
        let step = nice_step((max - min).max(1e-9) / 5.0);
        let (lo, hi) = ((min / step).floor() * step, ((max / step).ceil() * step).max(step));
        let label_w = size * 3.0;
        let (px0, px1, py0, py1) = (x + label_w, x + w - size, top + size * 0.5, bottom);
        let n = chart.categories.len().max(1);
        let horizontal = chart.kind == Kind::Bar;
        // Gridlines and value labels.
        let mut v = lo;
        while v <= hi + step / 2.0 {
            let t = (v - lo) / (hi - lo);
            if horizontal {
                let gx = px0 + t * (px1 - px0);
                let _ = write!(self.out, r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{grid}" stroke-width="{}"/><text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{soft}" text-anchor="middle">{}</text>"##, f(gx), f(py0), f(gx), f(py1), f(PT * 0.75), f(gx), f(py1 + size * 1.2), f(size), trim_number(v));
            } else {
                let gy = py1 - t * (py1 - py0);
                let _ = write!(self.out, r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{grid}" stroke-width="{}"/><text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{soft}" text-anchor="end">{}</text>"##, f(px0), f(gy), f(px1), f(gy), f(PT * 0.75), f(px0 - size * 0.4), f(gy + size * 0.35), f(size), trim_number(v));
            }
            v += step;
        }
        let along = |i: f64| if horizontal { py0 + (py1 - py0) * i / n as f64 } else { px0 + (px1 - px0) * i / n as f64 };
        let to = |v: f64| {
            let t = (v - lo) / (hi - lo);
            if horizontal { px0 + t * (px1 - px0) } else { py1 - t * (py1 - py0) }
        };
        for (i, cat) in chart.categories.iter().enumerate() {
            let mid = along(i as f64 + 0.5);
            if horizontal {
                let _ = write!(self.out, r##"<text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{soft}" text-anchor="end">{}</text>"##, f(px0 - size * 0.4), f(mid + size * 0.35), f(size), esc(cat));
            } else {
                let _ = write!(self.out, r##"<text x="{}" y="{}" font-family="{font}" font-size="{}" fill="{soft}" text-anchor="middle">{}</text>"##, f(mid), f(py1 + size * 1.2), f(size), esc(cat));
            }
        }
        let count = chart.series.len().max(1) as f64;
        for (s, (_, values)) in chart.series.iter().enumerate() {
            let colour = &accents[s % 6];
            if chart.kind == Kind::Line {
                let points: Vec<String> = values.iter().enumerate().map(|(i, v)| format!("{},{}", f(along(i as f64 + 0.5)), f(to(*v)))).collect();
                let _ = write!(self.out, r##"<polyline points="{}" fill="none" stroke="{colour}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round"/>"##, points.join(" "), f(PT * 2.25));
                continue;
            }
            for (i, v) in values.iter().enumerate() {
                let band = along(1.0) - along(0.0);
                let inner = band / (count + 1.0);
                let start = along(i as f64) + inner / 2.0 + inner * s as f64;
                let (a, b) = (to(0.0f64.max(lo)), to(*v));
                if horizontal {
                    let _ = write!(self.out, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{colour}"/>"##, f(a.min(b)), f(start), f((b - a).abs()), f(inner * 0.9));
                } else {
                    let _ = write!(self.out, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{colour}"/>"##, f(start), f(a.min(b)), f(inner * 0.9), f((b - a).abs()));
                }
            }
        }
        true
    }

    /// A table: its grid, cell fills from the cells or from the default
    /// table look, borders and cell text.
    fn table(&mut self, frame: &Frame, x0: f64, y0: f64) {
        let Some(tbl) = find_descendant(&frame.xml, "tbl") else { return };
        let columns: Vec<f64> = tbl
            .find(&["tblGrid"])
            .into_iter()
            .flat_map(|g| g.children_named("gridCol"))
            .map(|c| c.attr_i64("w").unwrap_or(0) as f64)
            .collect();
        let tbl_pr = tbl.child("tblPr");
        let flag = |name: &str| tbl_pr.and_then(|p| p.attr_bool(name)).unwrap_or(false);
        let (first_row, band_row, first_col) = (flag("firstRow"), flag("bandRow"), flag("firstCol"));
        let palette_accent = self.colour(&Colour::scheme("accent1"), None);
        let light = self.colour(&Colour::scheme("accent1").with("tint", 20_000), None);
        let lighter = self.colour(&Colour::scheme("accent1").with("tint", 40_000), None);
        let white = self.colour(&Colour::scheme("lt1"), None);
        let mut y = y0;
        let rows: Vec<&Element> = tbl.children_named("tr").collect();
        for (ri, tr) in rows.iter().enumerate() {
            let rh = tr.attr_i64("h").unwrap_or(370_840) as f64;
            let mut x = x0;
            let mut ci = 0;
            let cells: Vec<&Element> = tr.children_named("tc").collect();
            // Text may need more room than the row says; rows grow to fit.
            let mut row_h = rh;
            let mut pending = Vec::new();
            for tc in &cells {
                let span = tc.attr_i64("gridSpan").unwrap_or(1).max(1) as usize;
                let cw: f64 = columns.iter().skip(ci).take(span).sum();
                let merged = tc.attr_bool("hMerge").unwrap_or(false) || tc.attr_bool("vMerge").unwrap_or(false);
                pending.push((*tc, x, cw, ci, merged));
                x += columns.get(ci).copied().unwrap_or(0.0) * if merged { 1.0 } else { 0.0 } + if merged { 0.0 } else { cw };
                ci += if merged { 1 } else { span };
            }
            let mut texts = Vec::new();
            for (tc, cx, cw, ci, merged) in &pending {
                if *merged {
                    continue;
                }
                let tc_pr = tc.child("tcPr");
                let mar = |k: &str, d: f64| tc_pr.and_then(|p| p.attr_i64(k)).map_or(d, |v| v as f64);
                let (ml, mr, mt, mb) = (mar("marL", 91_440.0), mar("marR", 91_440.0), mar("marT", 45_720.0), mar("marB", 45_720.0));
                let header = first_row && ri == 0;
                let own_fill = tc_pr.and_then(|p| p.elements().find(|e| matches!(local(&e.name), "solidFill" | "gradFill" | "noFill" | "pattFill")).cloned());
                let fill = match own_fill {
                    Some(e) => self.fill_element(&e, None).unwrap_or(Paint::None),
                    None if header => Paint::Colour(palette_accent),
                    None if first_col && *ci == 0 => Paint::Colour(palette_accent),
                    None if band_row => Paint::Colour(if (ri + usize::from(!first_row)) % 2 == 1 { lighter } else { light }),
                    None => Paint::Colour(light),
                };
                let body = tc.child("txBody").map(adk_core::pptx::text::read_text_body).unwrap_or_else(TextBody::empty);
                let mut chain: Vec<&Element> = Vec::new();
                if let Some(d) = &self.ctx.pres.default_text_style {
                    chain.push(d);
                }
                let mut default_colour = self.colour(&Colour::scheme("tx1"), None);
                if header || (first_col && *ci == 0) {
                    default_colour = white;
                }
                let typeface = |name: &str| self.ctx.typeface(name);
                let palette = self.palette();
                let mut body = body;
                if header {
                    body.restyle(&|p| {
                        if p.bold.is_none() {
                            p.bold = Some(true);
                        }
                    });
                }
                let anchor = tc_pr.and_then(|p| p.attr("anchor")).and_then(Anchor::from_ooxml).unwrap_or(Anchor::Top);
                let tf = TextFrame {
                    width: (cw - ml - mr).max(PT),
                    height: (rh - mt - mb).max(0.0),
                    wrap: true,
                    anchor,
                    font_scale: 1.0,
                    line_reduction: 0.0,
                    chain: &chain,
                    palette,
                    typeface: &typeface,
                    default_colour,
                    slide_number: self.slide_number,
                    link_colour: palette.resolve(&Colour::scheme("hlink"), None),
                };
                let laid = layout::lay_out(&body, &tf);
                row_h = row_h.max(laid.height + mt + mb);
                texts.push((laid, *cx, *cw, fill, ml, mt));
            }
            for (laid, cx, cw, fill, _, _) in &texts {
                if !matches!(fill, Paint::None) {
                    let _ = write!(self.out, r#"<rect x="{}" y="{}" width="{}" height="{}"{}/>"#, f(*cx), f(y), f(*cw), f(row_h), fill.attr("fill"));
                }
                let _ = laid;
            }
            // The default look's white rules between cells.
            for (_, cx, cw, _, _, _) in &texts {
                let _ = write!(
                    self.out,
                    r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{}" stroke-width="12700"/>"#,
                    f(*cx),
                    f(y),
                    f(*cw),
                    f(row_h),
                    white.hex()
                );
            }
            for (mut laid, cx, _, _, ml, mt) in texts {
                // Re-anchor against the grown row.
                laid.offset = laid.offset.max(0.0);
                self.draw_laid(&laid, cx + ml, y + mt);
            }
            y += row_h;
        }
    }

    fn background(&mut self, background: Option<&Background>) {
        let size = self.ctx.pres.slide_size;
        let (w, h) = (size.cx.0 as f64, size.cy.0 as f64);
        let paint = match background {
            Some(Background::Fill(fill)) => self.fill(fill, None),
            Some(Background::Reference(r)) => {
                let colour = r.colour.as_ref().map(|c| self.colour(c, None));
                let list = self.ctx.theme.background_fills.clone();
                if r.idx >= 1001 {
                    self.style_fill(&list, r.idx as usize - 1001, colour)
                } else {
                    let list = self.ctx.theme.fill_styles.clone();
                    self.style_fill(&list, (r.idx as usize).saturating_sub(1), colour)
                }
            }
            None => Paint::Colour(Rgba::WHITE),
        };
        let paint = if matches!(paint, Paint::None) { Paint::Colour(Rgba::WHITE) } else { paint };
        let _ = write!(self.out, r#"<rect x="0" y="0" width="{}" height="{}"{}/>"#, f(w), f(h), paint.attr("fill"));
    }

    fn finish(self, opts: &Options) -> String {
        let size = self.ctx.pres.slide_size;
        let (w, h) = (size.cx.0 as f64, size.cy.0 as f64);
        let px_w = opts.width.unwrap_or(w / PT);
        let px_h = opts.height.unwrap_or(px_w * h / w);
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}" height="{}" viewBox="0 0 {} {}"><defs>{}</defs>{}</svg>"#,
            f(px_w.round()),
            f(px_h.round()),
            f(w),
            f(h),
            self.defs,
            self.out
        )
    }
}

fn insets(props: &adk_core::text::BodyProps) -> [f64; 4] {
    let d = [91_440.0, 45_720.0, 91_440.0, 45_720.0];
    let mut out = d;
    for (i, v) in props.insets.iter().enumerate() {
        if let Some(v) = v {
            out[i] = v.0 as f64;
        }
    }
    out
}

fn find_descendant<'e>(e: &'e Element, name: &str) -> Option<&'e Element> {
    if local(&e.name) == name {
        return Some(e);
    }
    e.elements().find_map(|c| find_descendant(c, name))
}

/// The background a slide shows: its own, its layout's or its master's.
fn background_of<'a>(ctx: &Context<'a>, slide: &'a Slide) -> Option<&'a Background> {
    slide.background.as_ref().or_else(|| ctx.layout.and_then(|l| l.background.as_ref())).or(ctx.master.background.as_ref())
}

/// Draw slide `index` as SVG, and say where each of its own shapes is.
pub fn slide(pres: &Presentation, index: usize, opts: &Options) -> Option<(String, Vec<Placed>)> {
    let slide = pres.slide(index)?;
    let ctx = Context::of(pres, slide)?;
    let mut w = Writer { ctx, out: String::new(), defs: String::new(), next_def: 0, opts, slide_number: index + 1, owner: (slide.part.clone(), slide.rels.clone()) };
    let (bg_part, bg_rels) = if slide.background.is_some() {
        (&slide.part, &slide.rels)
    } else if let Some(l) = w.ctx.layout.filter(|l| l.background.is_some()) {
        (&l.part, &l.rels)
    } else {
        (&w.ctx.master.part, &w.ctx.master.rels)
    };
    w.owner = (bg_part.clone(), bg_rels.clone());
    w.background(background_of(&w.ctx, slide));
    let mut placed = Vec::new();
    let master = w.ctx.master;
    let layout = w.ctx.layout;
    // The master's and layout's own shapes, not their placeholders.
    let show_master = layout.is_none_or(|l| l.show_master_shapes) && !pres.master_view;
    if show_master {
        let own: Vec<Shape> = master.tree.iter().filter(|s| s.placeholder().is_none()).cloned().collect();
        w.tree(&own, Level::Master, (&master.part, &master.rels), &mut placed, None);
    }
    if let Some(layout) = layout.filter(|_| !pres.master_view) {
        let own: Vec<Shape> = layout.tree.iter().filter(|s| s.placeholder().is_none()).cloned().collect();
        w.tree(&own, Level::Layout(layout), (&layout.part, &layout.rels), &mut placed, None);
    }
    w.tree(&slide.tree, Level::Slide(slide), (&slide.part, &slide.rels), &mut placed, None);
    Some((w.finish(opts), placed))
}

/// Draw only some shapes of slide `index`, with no background, cropped to
/// the box they cover: for Paste Special as a picture. Gives the SVG and the
/// box in EMU (x, y, width, height).
pub fn shapes(pres: &Presentation, index: usize, ids: &[u32], px_per_inch: f64) -> Option<(String, (i64, i64, i64, i64))> {
    let slide = pres.slide(index)?;
    let ctx = Context::of(pres, slide)?;
    let chosen: Vec<Shape> = slide.tree.iter().filter(|s| s.id().is_some_and(|id| ids.contains(&id))).cloned().collect();
    let opts = Options::default();
    let mut w = Writer { ctx, out: String::new(), defs: String::new(), next_def: 0, opts: &opts, slide_number: index + 1, owner: (slide.part.clone(), slide.rels.clone()) };
    let mut placed = Vec::new();
    w.tree(&chosen, Level::Slide(slide), (&slide.part, &slide.rels), &mut placed, None);
    let boxes: Vec<(f64, f64, f64, f64)> = chosen
        .iter()
        .filter_map(|s| {
            let ancestors = resolve::ancestors(&w.ctx, Level::Slide(slide), s);
            resolve::xfrm(s, &ancestors)
        })
        .map(|x| (x.off.x.0 as f64, x.off.y.0 as f64, x.ext.cx.0 as f64, x.ext.cy.0 as f64))
        .collect();
    if boxes.is_empty() {
        return None;
    }
    let pad = PT * 4.0;
    let x0 = boxes.iter().map(|b| b.0).fold(f64::MAX, f64::min) - pad;
    let y0 = boxes.iter().map(|b| b.1).fold(f64::MAX, f64::min) - pad;
    let x1 = boxes.iter().map(|b| b.0 + b.2).fold(f64::MIN, f64::max) + pad;
    let y1 = boxes.iter().map(|b| b.1 + b.3).fold(f64::MIN, f64::max) + pad;
    let (bw, bh) = ((x1 - x0).max(PT), (y1 - y0).max(PT));
    let scale = px_per_inch / 914_400.0;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}" height="{}" viewBox="{} {} {} {}"><defs>{}</defs>{}</svg>"#,
        f((bw * scale).round().max(1.0)),
        f((bh * scale).round().max(1.0)),
        f(x0),
        f(y0),
        f(bw),
        f(bh),
        w.defs,
        w.out
    );
    Some((svg, (x0 as i64, y0 as i64, bw as i64, bh as i64)))
}

/// Draw a layout, its placeholders showing their prompts, for the layout
/// gallery.
pub fn layout(pres: &Presentation, master: usize, layout_index: usize, opts: &Options) -> Option<String> {
    let ctx = Context::of_layout(pres, master, layout_index)?;
    let layout = ctx.layout?;
    let m = ctx.master;
    let mut w = Writer { ctx, out: String::new(), defs: String::new(), next_def: 0, opts, slide_number: 1, owner: (layout.part.clone(), layout.rels.clone()) };
    let bg = layout.background.as_ref().or(m.background.as_ref());
    if layout.background.is_none() {
        w.owner = (m.part.clone(), m.rels.clone());
    }
    w.background(bg);
    let mut placed = Vec::new();
    if layout.show_master_shapes {
        let own: Vec<Shape> = m.tree.iter().filter(|s| s.placeholder().is_none()).cloned().collect();
        w.tree(&own, Level::Master, (&m.part, &m.rels), &mut placed, None);
    }
    // Placeholders as outlines with their names, as the layout gallery
    // shows them.
    for shape in &layout.tree {
        match shape.placeholder() {
            None => w.shape(shape, Level::Layout(layout), (&layout.part, &layout.rels), &mut placed, None),
            Some(ph) if matches!(ph.kind.as_str(), "dt" | "ftr" | "sldNum") => {}
            Some(_) => {
                let ancestors = resolve::ancestors(&w.ctx, Level::Layout(layout), shape);
                if let Some(x) = resolve::xfrm(shape, &ancestors) {
                    let c = w.colour(&Colour::scheme("tx1").with("alpha", 35_000), None);
                    let _ = write!(
                        w.out,
                        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="38100" stroke-dasharray="76200 57150"/>"#,
                        f(x.off.x.0 as f64),
                        f(x.off.y.0 as f64),
                        f(x.ext.cx.0 as f64),
                        f(x.ext.cy.0 as f64),
                        c.hex(),
                        c.a
                    );
                }
            }
        }
    }
    Some(w.finish(opts))
}

/// The laid-out text of one shape on a slide, with the origin of its text
/// box, for placing a caret and mapping a click to a character.
pub fn shape_text(pres: &Presentation, index: usize, id: u32) -> Option<(Laid, f64, f64)> {
    let slide = pres.slide(index)?;
    let shape = slide.shape(id)?;
    let ctx = Context::of(pres, slide)?;
    let opts = Options::default();
    let w = Writer { ctx, out: String::new(), defs: String::new(), next_def: 0, opts: &opts, slide_number: index + 1, owner: (slide.part.clone(), slide.rels.clone()) };
    let ancestors = resolve::ancestors(&w.ctx, Level::Slide(slide), shape);
    let xfrm = resolve::xfrm(shape, &ancestors)?;
    let Shape::Sp(sp) = shape else { return None };
    let (x, y, wd, h) = (xfrm.off.x.0 as f64, xfrm.off.y.0 as f64, xfrm.ext.cx.0 as f64, xfrm.ext.cy.0 as f64);
    let geometry = sp.props.geometry.clone().unwrap_or_else(|| Geometry::preset("rect"));
    let tr = geometry::outline(&geometry, wd.max(1.0), h.max(1.0)).map(|o| o.text).unwrap_or(geometry::TextRect { l: 0.0, t: 0.0, r: wd, b: h });
    let style = sp.style.as_ref();
    let body = sp.text.clone().unwrap_or_else(TextBody::empty);
    let rect = (x + tr.l, y + tr.t, tr.r - tr.l, tr.b - tr.t);
    let laid = w.laid(&body, shape, &ancestors, rect, false, style);
    let props = resolve::body_props(shape, &ancestors);
    let [l, t, _, _] = insets(&props);
    Some((laid, rect.0 + l, rect.1 + t))
}

/// The resolved first-run style of a shape's text: what the font boxes on
/// the ribbon show while it is selected. `(family, size in points, bold,
/// italic, underline)`.
pub fn shape_font(pres: &Presentation, index: usize, id: u32) -> Option<(String, f64, bool, bool, bool)> {
    let slide = pres.slide(index)?;
    let shape = slide.shape(id)?;
    let ctx = Context::of(pres, slide)?;
    let ancestors = resolve::ancestors(&ctx, Level::Slide(slide), shape);
    let chain = resolve::list_chain(&ctx, shape, &ancestors, false);
    let body = shape.text()?;
    let paragraph = body.paragraphs.first()?;
    let mut style = crate::style::paragraph_style(&chain, paragraph).run;
    if let Some(run) = paragraph.runs.first() {
        crate::style::overlay_run_props(&mut style, run.props());
    } else if let Some(end) = &paragraph.end {
        crate::style::overlay_run_props(&mut style, end);
    }
    Some((ctx.typeface(&style.latin), f64::from(style.size) / 100.0, style.bold, style.italic, style.underline))
}

/// A round step for an axis: 1, 2 or 5 times a power of ten.
fn nice_step(raw: f64) -> f64 {
    let power = 10f64.powf(raw.log10().floor());
    let m = raw / power;
    power * if m <= 1.0 { 1.0 } else if m <= 2.0 { 2.0 } else if m <= 5.0 { 5.0 } else { 10.0 }
}

fn trim_number(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn a_blank_deck_draws_with_its_prompts_in_the_editor_only() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let editing = Options { editing: true, ..Options::default() };
        let (svg, placed) = slide(&pres, 0, &editing).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("Click to add title"));
        assert_eq!(placed.len(), 2);
        let (shown, _) = slide(&pres, 0, &Options::default()).unwrap();
        assert!(!shown.contains("Click to add title"));
    }

    #[test]
    fn typed_text_appears_and_parses_as_svg() {
        let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[1]);
        let slide_ref = pres.slide_mut(0).unwrap();
        slide_ref.tree[0].text_or_new().unwrap().set_plain_text("Quarterly <results> & plans");
        let (svg, _) = slide(&pres, 0, &Options::default()).unwrap();
        assert!(svg.contains("Quarterly"));
        assert!(svg.contains("&lt;results&gt;"));
        usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("valid svg");
    }

    #[test]
    fn every_layout_draws() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        for (r, _) in pres.layouts() {
            let svg = layout(&pres, r.master, r.layout, &Options::default()).unwrap();
            usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("valid svg");
        }
    }

    #[test]
    fn gradients_effects_text_extras_and_picture_fills_draw() {
        use adk_core::edit;
        let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let png = crate::raster::draw(r#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="red"/></svg>"#).unwrap().png().unwrap();
        let rel = edit::add_image_rel(&mut pres, 0, png.clone(), "png").unwrap();
        let s = pres.slide_mut(0).unwrap();
        s.background = Some(Background::Fill(edit::picture_fill(&rel)));
        let mut shape = adk_core::shape::new_preset(50, "rect", "Rectangle", Xfrm::new(0, 0, 914_400, 914_400));
        if let Shape::Sp(sp) = &mut shape {
            sp.props.fill = Some(edit::gradient_fill(&Colour::scheme("accent1"), &Colour::scheme("accent2"), 90));
            edit::set_effect(&mut sp.props, edit::Effect::Shadow);
        }
        let body = shape.text_or_new().unwrap();
        body.set_plain_text("Shadowed");
        body.restyle(&|p: &mut adk_core::text::RunProps| {
            p.set_shadow(true);
            p.set_char_spacing(Some(300));
            p.set_highlight(Some(Colour::srgb(0xFFFF00)));
        });
        s.tree.push(shape);
        let (svg, _) = slide(&pres, 0, &Options::default()).unwrap();
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains("<filter"));
        assert!(svg.contains("<pattern"));
        assert!(svg.contains("letter-spacing"));
        assert!(svg.contains("#ffff00") || svg.contains("#FFFF00"));
        usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("valid svg");
        crate::raster::draw(&svg).expect("draws");
        let (cut, (_, _, w, _)) = shapes(&pres, 0, &[50], 96.0).unwrap();
        assert!(w > 914_400);
        crate::raster::draw(&cut).expect("draws alone");
    }


    #[test]
    fn columns_and_turned_text_draw() {
        let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let s = pres.slide_mut(0).unwrap();
        let body = s.tree[1].text_or_new().unwrap();
        body.set_plain_text(&"Line of text\n".repeat(40));
        let e = body.body.xml.get_or_insert_with(|| Element::new("a:bodyPr"));
        e.set_attr("numCol", "2");
        let (two, _) = slide(&pres, 0, &Options::default()).unwrap();
        usvg::Tree::from_str(&two, &usvg::Options::default()).expect("valid svg");
        let s = pres.slide_mut(0).unwrap();
        s.tree[0].text_or_new().unwrap().set_plain_text("Up the side");
        s.tree[0].text_or_new().unwrap().body.vertical = Some("vert270".into());
        let (turned, _) = slide(&pres, 0, &Options::default()).unwrap();
        assert!(turned.contains("rotate(-90)"));
        usvg::Tree::from_str(&turned, &usvg::Options::default()).expect("valid svg");
    }

}
