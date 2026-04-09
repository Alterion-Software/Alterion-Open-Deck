//! Owned by WP1 (text engine and Home text). Written by the scaffold.
//!
//! Text bodies in and out of DrawingML. Writing patches the tree each piece
//! was read from, so the bullets, spacing and tabs WP1 has not modelled yet
//! stay exactly where they were.

use crate::text::{Align, Anchor, Autofit, BodyProps, ParaProps, Paragraph, Run, RunProps, TextBody};
use crate::units::{Angle, Emu, Hpt, Pct};
use crate::xml::{Element, Node};

use super::theme::{colour_in, solid_fill};

/// The children of `a:rPr`, in schema order.
pub(crate) const RPR_ORDER: [&str; 19] = [
    "ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight",
    "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "extLst",
];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
/// The children of `a:bodyPr`, in schema order.
const BODY_ORDER: [&str; 8] = ["prstTxWarp", "noAutofit", "normAutofit", "spAutoFit", "scene3d", "sp3d", "flatTx", "extLst"];
/// The children of a text body, in schema order.
const TX_BODY_ORDER: [&str; 3] = ["bodyPr", "lstStyle", "p"];

pub fn read_run_props(element: &Element) -> RunProps {
    RunProps {
        bold: element.attr_bool("b"),
        italic: element.attr_bool("i"),
        underline: element.attr("u").map(String::from),
        strike: element.attr("strike").map(String::from),
        size: element.attr_i64("sz").map(|v| Hpt(v as i32)),
        colour: element.child("solidFill").and_then(colour_in),
        latin: element.child("latin").and_then(|l| l.attr("typeface")).map(String::from),
        xml: Some(element.clone()),
    }
}

fn flag(value: Option<bool>) -> Option<String> {
    value.map(|on| if on { "1".into() } else { "0".into() })
}

/// Run properties as an element called `name` (`a:rPr`, `a:endParaRPr`,
/// `a:defRPr`). `None` when there is nothing to say and nothing was read.
pub fn write_run_props(props: &RunProps, name: &str) -> Option<Element> {
    if props.xml.is_none() && props.is_empty() {
        return None;
    }
    let mut e = props.xml.clone().unwrap_or_else(|| Element::new(name));
    e.name = name.to_string();
    e.put_attr("sz", props.size.map(|s| s.0.to_string()));
    e.put_attr("b", flag(props.bold));
    e.put_attr("i", flag(props.italic));
    e.put_attr("u", props.underline.clone());
    e.put_attr("strike", props.strike.clone());
    match &props.colour {
        Some(colour) => {
            e.remove_children(&FILLS);
            e.set_child(solid_fill(colour), &RPR_ORDER);
        }
        None => e.remove_children(&["solidFill"]),
    }
    match &props.latin {
        Some(face) => {
            let mut latin = e.child("latin").cloned().unwrap_or_else(|| Element::new("a:latin"));
            latin.set_attr("typeface", face.clone());
            e.set_child(latin, &RPR_ORDER);
        }
        None => e.remove_children(&["latin"]),
    }
    Some(e)
}

pub fn read_para_props(element: &Element) -> ParaProps {
    ParaProps {
        level: element.attr_i64("lvl").map_or(0, |l| l.clamp(0, 8) as u8),
        align: element.attr("algn").and_then(Align::from_ooxml),
        xml: Some(element.clone()),
    }
}

pub fn write_para_props(props: &ParaProps) -> Option<Element> {
    if props.xml.is_none() && props.level == 0 && props.align.is_none() {
        return None;
    }
    let mut e = props.xml.clone().unwrap_or_else(|| Element::new("a:pPr"));
    e.put_attr("lvl", (props.level > 0).then(|| props.level.to_string()));
    e.put_attr("algn", props.align.map(|a| a.ooxml().to_string()));
    Some(e)
}

fn read_run(element: &Element) -> Run {
    let props = || element.child("rPr").map(read_run_props).unwrap_or_default();
    match crate::xml::local(&element.name) {
        "r" => Run::Text { props: props(), text: element.child("t").map(|t| t.text()).unwrap_or_default() },
        "br" => Run::Break { props: props() },
        "fld" => Run::Field {
            kind: element.attr("type").unwrap_or_default().to_string(),
            id: element.attr("id").unwrap_or_default().to_string(),
            props: props(),
            text: element.child("t").map(|t| t.text()).unwrap_or_default(),
        },
        _ => Run::Other { xml: element.clone(), props: RunProps::default() },
    }
}

fn write_run(run: &Run) -> Element {
    let with_props = |mut e: Element, props: &RunProps| {
        if let Some(rpr) = write_run_props(props, "a:rPr") {
            e.children.insert(0, Node::Element(rpr));
        }
        e
    };
    match run {
        Run::Text { props, text } => with_props(Element::new("a:r"), props).with_child(Element::new("a:t").with_text(text.clone())),
        Run::Break { props } => with_props(Element::new("a:br"), props),
        Run::Field { kind, id, props, text } => {
            let mut e = with_props(Element::new("a:fld").with_attr("id", id.clone()), props);
            if !kind.is_empty() {
                e.set_attr("type", kind.clone());
            }
            e.with_child(Element::new("a:t").with_text(text.clone()))
        }
        Run::Other { xml, .. } => xml.clone(),
    }
}

pub fn read_paragraph(element: &Element) -> Paragraph {
    let mut paragraph = Paragraph::default();
    for child in element.elements() {
        match crate::xml::local(&child.name) {
            "pPr" => paragraph.props = read_para_props(child),
            "endParaRPr" => paragraph.end = Some(read_run_props(child)),
            _ => paragraph.runs.push(read_run(child)),
        }
    }
    paragraph
}

pub fn write_paragraph(paragraph: &Paragraph) -> Element {
    let mut e = Element::new("a:p");
    if let Some(ppr) = write_para_props(&paragraph.props) {
        e = e.with_child(ppr);
    }
    for run in &paragraph.runs {
        e = e.with_child(write_run(run));
    }
    if let Some(end) = paragraph.end.as_ref().and_then(|end| write_run_props(end, "a:endParaRPr")) {
        e = e.with_child(end);
    }
    e
}

pub fn read_body_props(element: &Element) -> BodyProps {
    let inset = |key: &str| element.attr_i64(key).map(Emu);
    let autofit = element.elements().find_map(|child| match crate::xml::local(&child.name) {
        "noAutofit" => Some(Autofit::Off),
        "normAutofit" => Some(Autofit::Shrink {
            font_scale: child.attr_i64("fontScale").map(|v| Pct(v as i32)),
            line_reduction: child.attr_i64("lnSpcReduction").map(|v| Pct(v as i32)),
        }),
        "spAutoFit" => Some(Autofit::Resize),
        _ => None,
    });
    BodyProps {
        insets: [inset("lIns"), inset("tIns"), inset("rIns"), inset("bIns")],
        anchor: element.attr("anchor").and_then(Anchor::from_ooxml),
        wrap: element.attr("wrap").map(|w| w != "none"),
        autofit,
        rotation: element.attr_i64("rot").map(|r| Angle(r as i32)),
        vertical: element.attr("vert").map(String::from),
        xml: Some(element.clone()),
    }
}

pub fn write_body_props(props: &BodyProps) -> Element {
    let mut e = props.xml.clone().unwrap_or_else(|| Element::new("a:bodyPr"));
    for (key, value) in ["lIns", "tIns", "rIns", "bIns"].iter().zip(props.insets) {
        e.put_attr(key, value.map(|v| v.0.to_string()));
    }
    e.put_attr("anchor", props.anchor.map(|a| a.ooxml().to_string()));
    e.put_attr("wrap", props.wrap.map(|w| if w { "square".into() } else { "none".into() }));
    e.put_attr("rot", props.rotation.map(|r| r.0.to_string()));
    e.put_attr("vert", props.vertical.clone());
    let fit = props.autofit.map(|fit| match fit {
        Autofit::Off => Element::new("a:noAutofit"),
        Autofit::Shrink { font_scale, line_reduction } => {
            let mut norm = e.child("normAutofit").cloned().unwrap_or_else(|| Element::new("a:normAutofit"));
            norm.put_attr("fontScale", font_scale.map(|v| v.0.to_string()));
            norm.put_attr("lnSpcReduction", line_reduction.map(|v| v.0.to_string()));
            norm
        }
        Autofit::Resize => Element::new("a:spAutoFit"),
    });
    e.remove_children(&["noAutofit", "normAutofit", "spAutoFit"]);
    if let Some(fit) = fit {
        e.set_child(fit, &BODY_ORDER);
    }
    e
}

pub fn read_text_body(element: &Element) -> TextBody {
    TextBody {
        body: element.child("bodyPr").map(read_body_props).unwrap_or_default(),
        list_style: element.child("lstStyle").cloned(),
        paragraphs: element.children_named("p").map(read_paragraph).collect(),
        xml: Some(element.clone()),
    }
}

/// A text body as an element called `name` (`p:txBody`, `a:txBody`).
pub fn write_text_body(body: &TextBody, name: &str) -> Element {
    let mut e = body.xml.clone().unwrap_or_else(|| Element::new(name));
    e.name = name.to_string();
    e.set_child(write_body_props(&body.body), &TX_BODY_ORDER);
    match &body.list_style {
        Some(style) => e.set_child(style.clone(), &TX_BODY_ORDER),
        // An empty list style is what every writer puts here.
        None => e.set_child(Element::new("a:lstStyle"), &TX_BODY_ORDER),
    }
    e.remove_children(&["p"]);
    let paragraphs: Vec<Element> = if body.paragraphs.is_empty() {
        // A text body with no paragraph is invalid; PowerPoint repairs it.
        vec![Element::new("a:p")]
    } else {
        body.paragraphs.iter().map(write_paragraph).collect()
    };
    // Paragraphs come after the body and list properties and before an
    // extension list, if there is one.
    let at = e.children.iter().position(|n| matches!(n, Node::Element(c) if c.is("extLst"))).unwrap_or(e.children.len());
    for (offset, p) in paragraphs.into_iter().enumerate() {
        e.children.insert(at + offset, Node::Element(p));
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Colour;

    fn parse(xml: &str) -> Element {
        crate::xml::parse(xml.as_bytes()).unwrap().root
    }

    const BODY: &str = r#"<p:txBody xmlns:a="a" xmlns:p="p"><a:bodyPr wrap="square" lIns="0" anchor="ctr"><a:normAutofit fontScale="90000"/></a:bodyPr><a:lstStyle/><a:p><a:pPr marL="342900" lvl="1" algn="r"><a:buFont typeface="Arial"/></a:pPr><a:r><a:rPr lang="en-GB" sz="2400" b="1" dirty="0"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:latin typeface="+mj-lt"/></a:rPr><a:t>Hello</a:t></a:r><a:br/><a:fld id="{1}" type="slidenum"><a:t>3</a:t></a:fld><a14:m xmlns:a14="x">math</a14:m><a:endParaRPr lang="en-GB" sz="2400"/></a:p></p:txBody>"#;

    #[test]
    fn a_text_body_reads_what_it_names() {
        let body = read_text_body(&parse(BODY));
        assert_eq!(body.body.anchor, Some(Anchor::Middle));
        assert_eq!(body.body.insets[0], Some(Emu(0)));
        assert_eq!(body.body.autofit, Some(Autofit::Shrink { font_scale: Some(Pct(90_000)), line_reduction: None }));
        let p = &body.paragraphs[0];
        assert_eq!(p.props.level, 1);
        assert_eq!(p.props.align, Some(Align::Right));
        assert_eq!(p.runs.len(), 4);
        let props = p.runs[0].props();
        assert_eq!(props.size, Some(Hpt(2400)));
        assert_eq!(props.bold, Some(true));
        assert_eq!(props.colour, Some(Colour::scheme("accent2")));
        assert_eq!(props.latin.as_deref(), Some("+mj-lt"));
        assert!(matches!(&p.runs[2], Run::Field { kind, text, .. } if kind == "slidenum" && text == "3"));
        assert_eq!(body.plain_text(), "Hello\u{b}3");
    }

    #[test]
    fn an_unchanged_body_writes_back_the_same_tree() {
        let element = parse(BODY);
        let written = write_text_body(&read_text_body(&element), "p:txBody");
        assert_eq!(written, element);
    }

    #[test]
    fn a_change_keeps_what_the_model_does_not_name() {
        let mut body = read_text_body(&parse(BODY));
        body.restyle(&|props| {
            props.italic = Some(true);
            props.colour = Some(Colour::srgb(0xFF0000));
        });
        body.reparagraph(&|props| props.align = Some(Align::Centre));
        let written = write_text_body(&body, "p:txBody");
        let p = written.child("p").unwrap();
        let ppr = p.child("pPr").unwrap();
        assert_eq!(ppr.attr("algn"), Some("ctr"));
        assert_eq!(ppr.attr("marL"), Some("342900"));
        assert!(ppr.child("buFont").is_some());
        let rpr = p.find(&["r", "rPr"]).unwrap();
        assert_eq!(rpr.attr("i"), Some("1"));
        assert_eq!(rpr.attr("lang"), Some("en-GB"));
        assert_eq!(rpr.find(&["solidFill", "srgbClr"]).unwrap().attr("val"), Some("FF0000"));
        // The colour stays before the font, as the schema wants.
        let names: Vec<&str> = rpr.elements().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a:solidFill", "a:latin"]);
        assert!(p.child("m").is_some(), "the equation is kept");
        let back = read_text_body(&written);
        assert_eq!(back.paragraphs[0].runs[0].props().italic, Some(true));
    }

    #[test]
    fn a_new_body_is_valid_and_small() {
        let mut body = TextBody::empty();
        body.set_plain_text("One\nTwo");
        let written = write_text_body(&body, "p:txBody").to_xml();
        assert_eq!(
            written,
            "<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>One</a:t></a:r></a:p><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:txBody>"
        );
        let empty = write_text_body(&TextBody::default(), "p:txBody");
        assert_eq!(empty.children_named("p").count(), 1);
    }
}
