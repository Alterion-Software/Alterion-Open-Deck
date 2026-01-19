//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! Shape trees in and out of PresentationML. Each shape is written by
//! patching the tree it was read from: the model's fields go in, everything
//! else stays.

use crate::shape::{
    Fill, Frame, FrameKind, Geometry, Group, Line, NonVisual, Pic, Placeholder, Shape, ShapeProps, ShapeStyle, Sp,
    StyleRef, Xfrm,
};
use crate::units::{Angle, Emu, Point, Size};
use crate::xml::{Element, Node, local};

use super::text::{read_text_body, write_text_body};
use super::theme::{colour_element, colour_in, solid_fill};

/// The children of `p:spPr`, in schema order.
const SP_PR_ORDER: [&str; 15] = [
    "xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln",
    "effectLst", "effectDag", "scene3d", "sp3d", "extLst",
];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const SP_ORDER: [&str; 5] = ["nvSpPr", "spPr", "style", "txBody", "extLst"];
const LN_ORDER: [&str; 12] = [
    "noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd",
    "tailEnd", "extLst",
];
/// What may stand in a shape tree beside the shapes themselves.
const TREE_FRAME: [&str; 3] = ["nvGrpSpPr", "grpSpPr", "extLst"];

// ------------------------------------------------------------- non-visual

fn read_nv(nv: Option<&Element>) -> NonVisual {
    let Some(nv) = nv else { return NonVisual::default() };
    let c = nv.child("cNvPr");
    let ph = nv.find(&["nvPr", "ph"]);
    NonVisual {
        id: c.and_then(|c| c.attr_i64("id")).unwrap_or(0) as u32,
        name: c.and_then(|c| c.attr("name")).unwrap_or_default().to_string(),
        descr: c.and_then(|c| c.attr("descr")).map(String::from),
        hidden: c.and_then(|c| c.attr_bool("hidden")).unwrap_or(false),
        placeholder: ph.map(|ph| Placeholder {
            kind: ph.attr("type").unwrap_or("obj").to_string(),
            idx: ph.attr_i64("idx").map(|i| i as u32),
        }),
        text_box: nv.elements().any(|e| local(&e.name).starts_with("cNv") && e.attr_bool("txBox") == Some(true)),
    }
}

/// Patch the non-visual properties into `nv` (`p:nvSpPr` and the rest),
/// whose shape-specific child is called `specific` (`p:cNvSpPr`).
fn write_nv(model: &NonVisual, existing: Option<&Element>, name: &str, specific: &str) -> Element {
    let mut nv = existing.cloned().unwrap_or_else(|| {
        Element::new(name)
            .with_child(Element::new("p:cNvPr"))
            .with_child(Element::new(specific))
            .with_child(Element::new("p:nvPr"))
    });
    let order = ["cNvPr", local(specific), "nvPr"];
    let c = nv.ensure_child("cNvPr", &order);
    c.set_attr("id", model.id.to_string());
    c.set_attr("name", model.name.clone());
    c.put_attr("descr", model.descr.clone());
    c.put_attr("hidden", model.hidden.then(|| "1".to_string()));
    if model.text_box {
        nv.ensure_child(local(specific), &order).set_attr("txBox", "1");
    } else if let Some(s) = nv.child_mut(local(specific)) {
        s.remove_attr("txBox");
    }
    let nv_pr = nv.ensure_child("nvPr", &order);
    match &model.placeholder {
        Some(ph) => {
            let mut e = nv_pr.child("ph").cloned().unwrap_or_else(|| Element::new("p:ph"));
            e.put_attr("type", (ph.kind != "obj").then(|| ph.kind.clone()));
            e.put_attr("idx", ph.idx.map(|i| i.to_string()));
            // `ph` comes first in `p:nvPr`.
            nv_pr.remove_children(&["ph"]);
            nv_pr.children.insert(0, Node::Element(e));
        }
        None => nv_pr.remove_children(&["ph"]),
    }
    nv
}

// ------------------------------------------------------------------ xfrm

pub fn read_xfrm(e: &Element) -> Xfrm {
    let pair = |name: &str, a: &str, b: &str| {
        e.child(name).map(|c| (c.attr_i64(a).unwrap_or(0), c.attr_i64(b).unwrap_or(0)))
    };
    let (x, y) = pair("off", "x", "y").unwrap_or((0, 0));
    let (cx, cy) = pair("ext", "cx", "cy").unwrap_or((0, 0));
    let child = pair("chOff", "x", "y").zip(pair("chExt", "cx", "cy")).map(|((x, y), (cx, cy))| {
        (Point { x: Emu(x), y: Emu(y) }, Size { cx: Emu(cx), cy: Emu(cy) })
    });
    Xfrm {
        off: Point { x: Emu(x), y: Emu(y) },
        ext: Size { cx: Emu(cx), cy: Emu(cy) },
        rot: Angle(e.attr_i64("rot").unwrap_or(0) as i32),
        flip_h: e.attr_bool("flipH").unwrap_or(false),
        flip_v: e.attr_bool("flipV").unwrap_or(false),
        child,
    }
}

pub fn write_xfrm(xfrm: &Xfrm, existing: Option<&Element>, name: &str) -> Element {
    let mut e = existing.cloned().unwrap_or_else(|| Element::new(name));
    e.put_attr("rot", (xfrm.rot.0 != 0).then(|| xfrm.rot.0.to_string()));
    e.put_attr("flipH", xfrm.flip_h.then(|| "1".to_string()));
    e.put_attr("flipV", xfrm.flip_v.then(|| "1".to_string()));
    let order = ["off", "ext", "chOff", "chExt"];
    let point = |name: &str, p: Point| Element::new(name).with_attr("x", p.x.0.to_string()).with_attr("y", p.y.0.to_string());
    let size = |name: &str, s: Size| Element::new(name).with_attr("cx", s.cx.0.to_string()).with_attr("cy", s.cy.0.to_string());
    e.set_child(point("a:off", xfrm.off), &order);
    e.set_child(size("a:ext", xfrm.ext), &order);
    match xfrm.child {
        Some((off, ext)) => {
            e.set_child(point("a:chOff", off), &order);
            e.set_child(size("a:chExt", ext), &order);
        }
        None => e.remove_children(&["chOff", "chExt"]),
    }
    e
}

// ------------------------------------------------------------ properties

pub fn read_fill(e: &Element) -> Option<Fill> {
    e.elements().find(|c| FILLS.contains(&local(&c.name))).map(|c| match local(&c.name) {
        "noFill" => Fill::None,
        "solidFill" => colour_in(c).map_or_else(|| Fill::Other(c.clone()), Fill::Solid),
        _ => Fill::Other(c.clone()),
    })
}

fn fill_element(fill: &Fill) -> Element {
    match fill {
        Fill::None => Element::new("a:noFill"),
        Fill::Solid(colour) => solid_fill(colour),
        Fill::Other(e) => e.clone(),
    }
}

fn read_geometry(e: &Element) -> Option<Geometry> {
    if let Some(prst) = e.child("prstGeom") {
        let adjust = prst
            .find(&["avLst"])
            .map(|av| {
                av.children_named("gd")
                    .filter_map(|gd| {
                        let value = gd.attr("fmla")?.strip_prefix("val ")?.trim().parse().ok()?;
                        Some((gd.attr("name")?.to_string(), value))
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Some(Geometry::Preset { name: prst.attr("prst").unwrap_or("rect").to_string(), adjust });
    }
    e.child("custGeom").map(|c| Geometry::Custom(c.clone()))
}

pub fn read_props(e: &Element) -> ShapeProps {
    ShapeProps {
        xfrm: e.child("xfrm").map(read_xfrm),
        geometry: read_geometry(e),
        fill: read_fill(e),
        line: e.child("ln").map(|ln| Line {
            width: ln.attr_i64("w").map(Emu),
            fill: read_fill(ln),
            xml: Some(ln.clone()),
        }),
        xml: Some(e.clone()),
    }
}

/// Shape properties as an element called `name` (`p:spPr`, `p:grpSpPr`).
pub fn write_props(props: &ShapeProps, name: &str) -> Element {
    let mut e = props.xml.clone().unwrap_or_else(|| Element::new(name));
    match &props.xfrm {
        Some(xfrm) => {
            let x = write_xfrm(xfrm, e.child("xfrm"), "a:xfrm");
            e.set_child(x, &SP_PR_ORDER);
        }
        None => e.remove_children(&["xfrm"]),
    }
    match &props.geometry {
        Some(Geometry::Preset { name, adjust }) => {
            e.remove_children(&["custGeom"]);
            let mut prst = e.child("prstGeom").cloned().unwrap_or_else(|| Element::new("a:prstGeom"));
            prst.set_attr("prst", name.clone());
            let mut av = Element::new("a:avLst");
            for (guide, value) in adjust {
                av = av.with_child(Element::new("a:gd").with_attr("name", guide.clone()).with_attr("fmla", format!("val {value}")));
            }
            prst.set_child(av, &["avLst"]);
            e.set_child(prst, &SP_PR_ORDER);
        }
        Some(Geometry::Custom(custom)) => {
            e.remove_children(&["prstGeom"]);
            e.set_child(custom.clone(), &SP_PR_ORDER);
        }
        None => e.remove_children(&["prstGeom", "custGeom"]),
    }
    e.remove_children(&FILLS);
    if let Some(fill) = &props.fill {
        e.set_child(fill_element(fill), &SP_PR_ORDER);
    }
    match &props.line {
        Some(line) => {
            let mut ln = line.xml.clone().unwrap_or_else(|| Element::new("a:ln"));
            ln.put_attr("w", line.width.map(|w| w.0.to_string()));
            ln.remove_children(&["noFill", "solidFill", "gradFill", "pattFill"]);
            if let Some(fill) = &line.fill {
                ln.set_child(fill_element(fill), &LN_ORDER);
            }
            e.set_child(ln, &SP_PR_ORDER);
        }
        None => e.remove_children(&["ln"]),
    }
    e
}

fn read_style_ref(e: Option<&Element>) -> StyleRef {
    StyleRef {
        idx: e.and_then(|e| e.attr_i64("idx")).unwrap_or(0) as u32,
        colour: e.and_then(colour_in),
    }
}

fn read_style(e: &Element) -> ShapeStyle {
    let font = e.child("fontRef");
    ShapeStyle {
        line: read_style_ref(e.child("lnRef")),
        fill: read_style_ref(e.child("fillRef")),
        effect: read_style_ref(e.child("effectRef")),
        font: (font.and_then(|f| f.attr("idx")).unwrap_or("minor").to_string(), font.and_then(colour_in)),
        xml: Some(e.clone()),
    }
}

fn write_style(style: &ShapeStyle) -> Element {
    let order = ["lnRef", "fillRef", "effectRef", "fontRef"];
    let mut e = style.xml.clone().unwrap_or_else(|| Element::new("p:style"));
    let mut put = |name: &str, idx: String, colour: &Option<crate::theme::Colour>| {
        let mut r = e.child(name).cloned().unwrap_or_else(|| Element::new(format!("a:{name}")));
        r.set_attr("idx", idx);
        r.children.clear();
        if let Some(colour) = colour {
            r.children.push(Node::Element(colour_element(colour)));
        }
        e.set_child(r, &order);
    };
    put("lnRef", style.line.idx.to_string(), &style.line.colour);
    put("fillRef", style.fill.idx.to_string(), &style.fill.colour);
    put("effectRef", style.effect.idx.to_string(), &style.effect.colour);
    put("fontRef", style.font.0.clone(), &style.font.1);
    e
}

// ----------------------------------------------------------------- shapes

fn read_sp(e: &Element) -> Sp {
    Sp {
        nv: read_nv(e.elements().find(|c| local(&c.name).starts_with("nv"))),
        props: e.child("spPr").map(read_props).unwrap_or_default(),
        style: e.child("style").map(read_style),
        text: e.child("txBody").map(read_text_body),
        xml: Some(e.clone()),
    }
}

fn write_sp(sp: &Sp, name: &str) -> Element {
    let connector = local(name) == "cxnSp";
    let (nv_name, specific) = if connector { ("p:nvCxnSpPr", "p:cNvCxnSpPr") } else { ("p:nvSpPr", "p:cNvSpPr") };
    let mut e = sp.xml.clone().unwrap_or_else(|| Element::new(name));
    let order: [&str; 5] = if connector { ["nvCxnSpPr", "spPr", "style", "txBody", "extLst"] } else { SP_ORDER };
    let nv = write_nv(&sp.nv, e.child(local(nv_name)), nv_name, specific);
    e.set_child(nv, &order);
    e.set_child(write_props(&sp.props, "p:spPr"), &order);
    match &sp.style {
        Some(style) => e.set_child(write_style(style), &order),
        None => e.remove_children(&["style"]),
    }
    match &sp.text {
        Some(body) => e.set_child(write_text_body(body, "p:txBody"), &order),
        None => e.remove_children(&["txBody"]),
    }
    e
}

fn read_pic(e: &Element) -> Pic {
    let blip_fill = e.child("blipFill");
    Pic {
        nv: read_nv(e.child("nvPicPr")),
        props: e.child("spPr").map(read_props).unwrap_or_default(),
        embed: blip_fill.and_then(|b| b.child("blip")).and_then(|b| b.attr("r:embed")).map(String::from),
        extras: blip_fill.map(super::picture::read_extras),
        xml: Some(e.clone()),
    }
}

fn write_pic(pic: &Pic) -> Element {
    let order = ["nvPicPr", "blipFill", "spPr", "style", "extLst"];
    let mut e = pic.xml.clone().unwrap_or_else(|| Element::new("p:pic"));
    let nv = write_nv(&pic.nv, e.child("nvPicPr"), "p:nvPicPr", "p:cNvPicPr");
    e.set_child(nv, &order);
    let blip_fill = super::picture::write_blip_fill(pic, e.child("blipFill"));
    e.set_child(blip_fill, &order);
    e.set_child(write_props(&pic.props, "p:spPr"), &order);
    e
}

fn read_group(e: &Element) -> Group {
    Group {
        nv: read_nv(e.child("nvGrpSpPr")),
        props: e.child("grpSpPr").map(read_props).unwrap_or_default(),
        children: read_tree(e),
        xml: Some(e.clone()),
    }
}

fn write_group(group: &Group) -> Element {
    let mut e = group.xml.clone().unwrap_or_else(|| Element::new("p:grpSp"));
    let nv = write_nv(&group.nv, e.child("nvGrpSpPr"), "p:nvGrpSpPr", "p:cNvGrpSpPr");
    e.set_child(nv, &TREE_FRAME);
    e.set_child(write_props(&group.props, "p:grpSpPr"), &TREE_FRAME);
    write_tree(&mut e, &group.children);
    e
}

fn frame_kind(uri: &str) -> FrameKind {
    if uri.ends_with("/table") {
        FrameKind::Table
    } else if uri.ends_with("/chart") {
        FrameKind::Chart
    } else if uri.ends_with("/diagram") {
        FrameKind::Diagram
    } else if uri.ends_with("/ole") {
        FrameKind::Ole
    } else {
        FrameKind::Other
    }
}

fn read_frame(e: &Element) -> Frame {
    let data = e.find(&["graphic", "graphicData"]);
    let kind = frame_kind(data.and_then(|d| d.attr("uri")).unwrap_or_default());
    Frame {
        nv: read_nv(e.child("nvGraphicFramePr")),
        xfrm: e.child("xfrm").map(read_xfrm),
        kind,
        table: data.and_then(|d| d.child("tbl")).map(super::table::read_grid),
        xml: e.clone(),
    }
}

fn write_frame(frame: &Frame) -> Element {
    let order = ["nvGraphicFramePr", "xfrm", "graphic", "extLst"];
    let mut e = frame.xml.clone();
    let nv = write_nv(&frame.nv, e.child("nvGraphicFramePr"), "p:nvGraphicFramePr", "p:cNvGraphicFramePr");
    e.set_child(nv, &order);
    if let Some(xfrm) = &frame.xfrm {
        let x = write_xfrm(xfrm, e.child("xfrm"), "p:xfrm");
        e.set_child(x, &order);
    }
    e
}

pub fn read_shape(e: &Element) -> Shape {
    match local(&e.name) {
        "sp" => Shape::Sp(read_sp(e)),
        "cxnSp" => Shape::Connector(read_sp(e)),
        "pic" => Shape::Pic(read_pic(e)),
        "grpSp" => Shape::Group(read_group(e)),
        "graphicFrame" => Shape::Frame(read_frame(e)),
        _ => Shape::Other(e.clone()),
    }
}

pub fn write_shape(shape: &Shape) -> Element {
    match shape {
        Shape::Sp(sp) => write_sp(sp, "p:sp"),
        Shape::Connector(sp) => write_sp(sp, "p:cxnSp"),
        Shape::Pic(pic) => write_pic(pic),
        Shape::Group(group) => write_group(group),
        Shape::Frame(frame) => write_frame(frame),
        Shape::Other(e) => e.clone(),
    }
}

/// The shapes of a `p:spTree` or `p:grpSp`.
pub fn read_tree(container: &Element) -> Vec<Shape> {
    container.elements().filter(|e| !TREE_FRAME.contains(&local(&e.name))).map(read_shape).collect()
}

/// Put `shapes` into a `p:spTree` or `p:grpSp` in place of the ones it had,
/// after its own properties and before its extension list.
pub fn write_tree(container: &mut Element, shapes: &[Shape]) {
    container.children.retain(|node| match node {
        Node::Element(e) => TREE_FRAME.contains(&local(&e.name)),
        Node::Text(_) => false,
        Node::Raw(_) => true,
    });
    let at = container
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.is("extLst")))
        .unwrap_or(container.children.len());
    for (offset, shape) in shapes.iter().enumerate() {
        container.children.insert(at + offset, Node::Element(write_shape(shape)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Colour;

    fn parse(xml: &str) -> Element {
        crate::xml::parse(xml.as_bytes()).unwrap().root
    }

    const TREE: &str = r#"<p:spTree xmlns:a="a" xmlns:p="p" xmlns:r="r"><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1" descr="alt"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm rot="5400000" flipH="1"><a:off x="10" y="20"/><a:ext cx="300" cy="400"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 25000"/></a:avLst></a:prstGeom><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:ln w="12700"><a:noFill/></a:ln><a:effectLst><a:glow rad="1"/></a:effectLst></p:spPr><p:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Hi</a:t></a:r></a:p></p:txBody></p:sp><p:pic><p:nvPicPr><p:cNvPr id="3" name="Picture 2"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:srcRect l="10000"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="1" y="2"/><a:ext cx="3" cy="4"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic><p:grpSp><p:nvGrpSpPr><p:cNvPr id="4" name="Group 3"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/><a:chOff x="0" y="0"/><a:chExt cx="20" cy="20"/></a:xfrm></p:grpSpPr><p:cxnSp><p:nvCxnSpPr><p:cNvPr id="5" name="Connector 4"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr><a:prstGeom prst="line"><a:avLst/></a:prstGeom></p:spPr></p:cxnSp></p:grpSp><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="6" name="Table 5"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="50"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblGrid><a:gridCol w="50"/><a:gridCol w="50"/></a:tblGrid><a:tr h="25"/><a:tr h="25"/></a:tbl></a:graphicData></a:graphic></p:graphicFrame><p:contentPart r:id="rId9"/><p:extLst/></p:spTree>"#;

    #[test]
    fn a_tree_reads_every_kind_of_shape() {
        let tree = read_tree(&parse(TREE));
        assert_eq!(tree.len(), 5);
        let Shape::Sp(title) = &tree[0] else { panic!("the title is a shape") };
        assert_eq!(title.nv.placeholder, Some(Placeholder { kind: "title".into(), idx: None }));
        assert_eq!(title.nv.descr.as_deref(), Some("alt"));
        let xfrm = title.props.xfrm.unwrap();
        assert_eq!((xfrm.off.x, xfrm.ext.cy, xfrm.rot, xfrm.flip_h), (Emu(10), Emu(400), Angle(5_400_000), true));
        assert_eq!(title.props.geometry, Some(Geometry::Preset { name: "roundRect".into(), adjust: vec![("adj".into(), 25_000)] }));
        assert_eq!(title.props.fill, Some(Fill::Solid(Colour::srgb(0x00FF00))));
        assert_eq!(title.props.line.as_ref().unwrap().width, Some(Emu(12_700)));
        assert_eq!(title.style.as_ref().unwrap().fill.idx, 1);
        let Shape::Pic(pic) = &tree[1] else { panic!("a picture") };
        assert_eq!(pic.embed.as_deref(), Some("rId2"));
        assert_eq!(pic.extras.unwrap().crop[0].0, 10_000);
        let Shape::Group(group) = &tree[2] else { panic!("a group") };
        assert!(matches!(group.children[0], Shape::Connector(_)));
        assert!(group.props.xfrm.unwrap().child.is_some());
        let Shape::Frame(frame) = &tree[3] else { panic!("a frame") };
        assert_eq!(frame.kind, FrameKind::Table);
        assert_eq!(frame.table.as_ref().unwrap().columns.len(), 2);
        assert!(matches!(tree[4], Shape::Other(_)));
    }

    #[test]
    fn an_unchanged_tree_writes_back_the_same() {
        let source = parse(TREE);
        let mut written = source.clone();
        write_tree(&mut written, &read_tree(&source));
        assert_eq!(written, source);
    }

    #[test]
    fn a_moved_shape_keeps_its_effects_and_locks() {
        let source = parse(TREE);
        let mut tree = read_tree(&source);
        if let Some(Some(xfrm)) = tree[0].xfrm_mut() {
            xfrm.off.x = Emu(999);
        }
        let mut written = source.clone();
        write_tree(&mut written, &tree);
        let sp = written.child("sp").unwrap();
        assert_eq!(sp.find(&["spPr", "xfrm", "off"]).unwrap().attr("x"), Some("999"));
        assert_eq!(sp.find(&["spPr", "xfrm"]).unwrap().attr("rot"), Some("5400000"));
        assert!(sp.find(&["spPr", "effectLst", "glow"]).is_some());
        assert!(sp.find(&["nvSpPr", "cNvSpPr", "spLocks"]).is_some());
        assert!(written.elements().last().unwrap().is("extLst"), "the extension list stays last");
    }

    #[test]
    fn a_new_shape_is_written_whole() {
        let shape = crate::shape::new_preset(7, "ellipse", "Oval", Xfrm::new(1, 2, 3, 4));
        let e = write_shape(&shape);
        assert_eq!(e.find(&["nvSpPr", "cNvPr"]).unwrap().attr("id"), Some("7"));
        assert_eq!(e.find(&["spPr", "prstGeom"]).unwrap().attr("prst"), Some("ellipse"));
        assert_eq!(e.find(&["style", "fillRef"]).unwrap().attr("idx"), Some("1"));
        assert!(e.find(&["txBody", "p"]).is_some());
        let names: Vec<&str> = e.elements().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["p:nvSpPr", "p:spPr", "p:style", "p:txBody"]);
        // And it reads back as what it was.
        assert_eq!(read_shape(&e).id(), Some(7));
        let text_box = write_shape(&crate::shape::new_text_box(8, Xfrm::new(0, 0, 1, 1)));
        assert_eq!(text_box.find(&["nvSpPr", "cNvSpPr"]).unwrap().attr("txBox"), Some("1"));
        assert!(text_box.find(&["spPr", "noFill"]).is_some());
    }
}
