//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! The shape tree of a slide, a layout or a master. Every shape keeps the
//! tree it was read from in `xml`; the writer patches what the model names
//! into that tree, so whatever it does not name comes back unchanged.

use crate::picture::PictureExtras;
use crate::table::Table;
use crate::text::TextBody;
use crate::theme::Colour;
use crate::units::{Angle, Emu, Point, Size};
use crate::xml::Element;

/// `p:ph`: which placeholder of the layout and master a shape stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    /// `type`, as written. Absent means `obj`.
    pub kind: String,
    pub idx: Option<u32>,
}

impl Placeholder {
    /// Whether this placeholder takes the master's title style.
    pub fn is_title(&self) -> bool {
        matches!(self.kind.as_str(), "title" | "ctrTitle")
    }
}

/// The non-visual properties every shape has.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NonVisual {
    pub id: u32,
    pub name: String,
    /// Alt text.
    pub descr: Option<String>,
    pub hidden: bool,
    pub placeholder: Option<Placeholder>,
    /// `txBox="1"`: drawn by the Text Box command rather than as a shape.
    pub text_box: bool,
}

/// `a:xfrm`: where a shape is, how big, turned and flipped. A group also
/// says the box its children are laid out in.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Xfrm {
    pub off: Point,
    pub ext: Size,
    pub rot: Angle,
    pub flip_h: bool,
    pub flip_v: bool,
    pub child: Option<(Point, Size)>,
}

impl Xfrm {
    pub fn new(x: i64, y: i64, cx: i64, cy: i64) -> Self {
        Xfrm {
            off: Point { x: Emu(x), y: Emu(y) },
            ext: Size { cx: Emu(cx), cy: Emu(cy) },
            ..Xfrm::default()
        }
    }

    pub fn contains(&self, x: i64, y: i64) -> bool {
        x >= self.off.x.0 && y >= self.off.y.0 && x <= self.off.x.0 + self.ext.cx.0 && y <= self.off.y.0 + self.ext.cy.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// `a:prstGeom prst="..."` with its `a:avLst` adjust values, by guide
    /// name. An empty list means the preset's defaults.
    Preset { name: String, adjust: Vec<(String, i64)> },
    /// `a:custGeom`, kept whole until WP2 reads its paths.
    Custom(Element),
}

impl Geometry {
    pub fn preset(name: &str) -> Self {
        Geometry::Preset { name: name.to_string(), adjust: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// `a:noFill`.
    None,
    /// `a:solidFill`.
    Solid(Colour),
    /// A gradient, picture, pattern or group fill, kept whole.
    Other(Element),
}

/// `a:ln`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub width: Option<Emu>,
    pub fill: Option<Fill>,
    pub xml: Option<Element>,
}

/// `p:spPr`: what the shape says about itself, before any style or
/// placeholder fills the gaps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeProps {
    pub xfrm: Option<Xfrm>,
    pub geometry: Option<Geometry>,
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub xml: Option<Element>,
}

/// One reference of `p:style` into the theme's style lists.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleRef {
    pub idx: u32,
    pub colour: Option<Colour>,
}

/// `p:style`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeStyle {
    pub line: StyleRef,
    pub fill: StyleRef,
    pub effect: StyleRef,
    /// `a:fontRef idx` (`major`, `minor` or `none`) and its colour.
    pub font: (String, Option<Colour>),
    pub xml: Option<Element>,
}

/// `p:sp`, and `p:cxnSp` (a connector) with no text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sp {
    pub nv: NonVisual,
    pub props: ShapeProps,
    pub style: Option<ShapeStyle>,
    pub text: Option<TextBody>,
    pub xml: Option<Element>,
}

/// `p:pic`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pic {
    pub nv: NonVisual,
    pub props: ShapeProps,
    /// `a:blip r:embed`: the relationship to the picture part.
    pub embed: Option<String>,
    pub extras: Option<PictureExtras>,
    pub xml: Option<Element>,
}

/// `p:grpSp`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Group {
    pub nv: NonVisual,
    pub props: ShapeProps,
    pub children: Vec<Shape>,
    pub xml: Option<Element>,
}

/// What a `p:graphicFrame` holds, from its `a:graphicData uri`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Table,
    Chart,
    Diagram,
    Ole,
    Other,
}

/// `p:graphicFrame`: a table, chart, SmartArt or embedded object. Kept whole
/// apart from its position; the packages that model each kind read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub nv: NonVisual,
    pub xfrm: Option<Xfrm>,
    pub kind: FrameKind,
    /// The table's shape, for drawing its grid, until WP7 models tables.
    pub table: Option<Table>,
    pub xml: Element,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Sp(Sp),
    Connector(Sp),
    Pic(Pic),
    Group(Group),
    Frame(Frame),
    /// Anything else in a shape tree (`p:contentPart`,
    /// `mc:AlternateContent`), kept whole.
    Other(Element),
}

impl Shape {
    pub fn nv(&self) -> Option<&NonVisual> {
        match self {
            Shape::Sp(sp) | Shape::Connector(sp) => Some(&sp.nv),
            Shape::Pic(pic) => Some(&pic.nv),
            Shape::Group(group) => Some(&group.nv),
            Shape::Frame(frame) => Some(&frame.nv),
            Shape::Other(_) => None,
        }
    }

    pub fn nv_mut(&mut self) -> Option<&mut NonVisual> {
        match self {
            Shape::Sp(sp) | Shape::Connector(sp) => Some(&mut sp.nv),
            Shape::Pic(pic) => Some(&mut pic.nv),
            Shape::Group(group) => Some(&mut group.nv),
            Shape::Frame(frame) => Some(&mut frame.nv),
            Shape::Other(_) => None,
        }
    }

    pub fn id(&self) -> Option<u32> {
        self.nv().map(|nv| nv.id)
    }

    pub fn placeholder(&self) -> Option<&Placeholder> {
        self.nv().and_then(|nv| nv.placeholder.as_ref())
    }

    /// The transform the shape states itself, if any.
    pub fn xfrm(&self) -> Option<&Xfrm> {
        match self {
            Shape::Sp(sp) | Shape::Connector(sp) => sp.props.xfrm.as_ref(),
            Shape::Pic(pic) => pic.props.xfrm.as_ref(),
            Shape::Group(group) => group.props.xfrm.as_ref(),
            Shape::Frame(frame) => frame.xfrm.as_ref(),
            Shape::Other(_) => None,
        }
    }

    pub fn xfrm_mut(&mut self) -> Option<&mut Option<Xfrm>> {
        match self {
            Shape::Sp(sp) | Shape::Connector(sp) => Some(&mut sp.props.xfrm),
            Shape::Pic(pic) => Some(&mut pic.props.xfrm),
            Shape::Group(group) => Some(&mut group.props.xfrm),
            Shape::Frame(frame) => Some(&mut frame.xfrm),
            Shape::Other(_) => None,
        }
    }

    pub fn text(&self) -> Option<&TextBody> {
        match self {
            Shape::Sp(sp) => sp.text.as_ref(),
            _ => None,
        }
    }

    pub fn text_mut(&mut self) -> Option<&mut TextBody> {
        match self {
            Shape::Sp(sp) => sp.text.as_mut(),
            _ => None,
        }
    }

    /// A shape that can hold text: an `p:sp`, given a text body if it has
    /// none yet.
    pub fn text_or_new(&mut self) -> Option<&mut TextBody> {
        match self {
            Shape::Sp(sp) => Some(sp.text.get_or_insert_with(TextBody::empty)),
            _ => None,
        }
    }

    /// What the Selection Pane and the status bar call it.
    pub fn name(&self) -> &str {
        self.nv().map_or("", |nv| nv.name.as_str())
    }
}

/// The largest shape id in a tree, groups included.
pub fn max_id(tree: &[Shape]) -> u32 {
    tree.iter()
        .map(|shape| match shape {
            Shape::Group(group) => group.nv.id.max(max_id(&group.children)),
            other => other.id().unwrap_or(0),
        })
        .max()
        .unwrap_or(0)
}

/// A new preset shape, as Insert, Shapes makes one: themed by the style
/// matrix (accent fill, darker outline, light text), so it follows the deck's
/// theme as PowerPoint's own shapes do.
pub fn new_preset(id: u32, preset: &str, display: &str, xfrm: Xfrm) -> Shape {
    let line_like = matches!(preset, "line" | "straightConnector1");
    Shape::Sp(Sp {
        nv: NonVisual { id, name: format!("{display} {}", id.saturating_sub(1).max(1)), ..NonVisual::default() },
        props: ShapeProps { xfrm: Some(xfrm), geometry: Some(Geometry::preset(preset)), ..ShapeProps::default() },
        style: Some(ShapeStyle {
            line: StyleRef { idx: if line_like { 1 } else { 2 }, colour: Some(Colour::scheme("accent1").with("shade", 15_000)) },
            fill: StyleRef { idx: if line_like { 0 } else { 1 }, colour: Some(Colour::scheme("accent1")) },
            effect: StyleRef { idx: 0, colour: Some(Colour::scheme("accent1")) },
            font: ("minor".into(), Some(Colour::scheme("lt1"))),
            xml: None,
        }),
        text: (!line_like).then(|| {
            let mut body = TextBody::empty();
            body.body.anchor = Some(crate::text::Anchor::Middle);
            body.paragraphs[0].props.align = Some(crate::text::Align::Centre);
            body
        }),
        xml: None,
    })
}

/// A new text box, as Insert, Text Box makes one: no fill, no line, text
/// that wraps and a box that grows to fit it.
pub fn new_text_box(id: u32, xfrm: Xfrm) -> Shape {
    let mut body = TextBody::empty();
    body.body.wrap = Some(true);
    body.body.autofit = Some(crate::text::Autofit::Resize);
    Shape::Sp(Sp {
        nv: NonVisual { id, name: format!("TextBox {}", id.saturating_sub(1).max(1)), text_box: true, ..NonVisual::default() },
        props: ShapeProps {
            xfrm: Some(xfrm),
            geometry: Some(Geometry::preset("rect")),
            fill: Some(Fill::None),
            ..ShapeProps::default()
        },
        style: None,
        text: Some(body),
        xml: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_found_inside_groups() {
        let inner = new_preset(9, "rect", "Rectangle", Xfrm::new(0, 0, 10, 10));
        let group = Shape::Group(Group {
            nv: NonVisual { id: 4, ..NonVisual::default() },
            children: vec![inner],
            ..Group::default()
        });
        let tree = vec![new_text_box(2, Xfrm::new(0, 0, 10, 10)), group];
        assert_eq!(max_id(&tree), 9);
        assert_eq!(max_id(&[]), 0);
    }

    #[test]
    fn a_line_has_no_fill_and_no_text() {
        let Shape::Sp(line) = new_preset(3, "line", "Straight Connector", Xfrm::new(0, 0, 100, 0)) else {
            panic!("a line is a shape");
        };
        assert!(line.text.is_none());
        assert_eq!(line.style.unwrap().fill.idx, 0);
        let Shape::Sp(rect) = new_preset(3, "rect", "Rectangle", Xfrm::new(0, 0, 100, 50)) else {
            panic!("a rectangle is a shape");
        };
        assert_eq!(rect.nv.name, "Rectangle 2");
        assert!(rect.text.is_some());
    }

    #[test]
    fn a_point_on_the_edge_is_inside() {
        let xfrm = Xfrm::new(10, 20, 30, 40);
        assert!(xfrm.contains(10, 20));
        assert!(xfrm.contains(40, 60));
        assert!(!xfrm.contains(41, 60));
    }
}
