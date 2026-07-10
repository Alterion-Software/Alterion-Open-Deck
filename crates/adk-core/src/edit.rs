//! Edits the application makes that reach past one shape: pictures and
//! tables into a slide, a theme onto the deck, paragraph formatting the
//! model keeps in kept XML, find and replace, headers and footers.

use crate::pptx::package::{Rel, rel_type, relative_target};
use crate::presentation::Presentation;
use crate::shape::{Frame, FrameKind, NonVisual, Pic, Shape, ShapeProps, Xfrm};
use crate::text::{ParaProps, Run, TextBody};
use crate::theme::ThemeSpec;
use crate::xml::{Element, Node};

/// The children of `a:pPr`, in schema order.
const PPR_ORDER: [&str; 15] = [
    "lnSpc", "spcBef", "spcAft", "buClrTx", "buClr", "buSzTx", "buSzPct", "buSzPts", "buFontTx", "buFont", "buNone",
    "buAutoNum", "buChar", "buBlip", "tabLst",
];

/// What a paragraph's bullet becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulletChoice {
    None,
    Char(String),
    Number(String),
}

impl ParaProps {
    fn element(&mut self) -> &mut Element {
        self.xml.get_or_insert_with(|| Element::new("a:pPr"))
    }

    /// Set or clear the bullet. A bullet gets a hanging indent when the
    /// paragraph has none of its own.
    pub fn set_bullet(&mut self, bullet: &BulletChoice) {
        let level = i64::from(self.level);
        let e = self.element();
        e.remove_children(&["buNone", "buAutoNum", "buChar", "buBlip", "buFont"]);
        match bullet {
            BulletChoice::None => {
                e.set_child(Element::new("a:buNone"), &PPR_ORDER);
                e.set_attr("marL", (level * 457_200).to_string());
                e.set_attr("indent", "0");
            }
            BulletChoice::Char(ch) => {
                e.set_child(Element::new("a:buFont").with_attr("typeface", "Arial"), &PPR_ORDER);
                e.set_child(Element::new("a:buChar").with_attr("char", ch.clone()), &PPR_ORDER);
                e.set_attr("marL", (228_600 + level * 457_200).to_string());
                e.set_attr("indent", "-228600");
            }
            BulletChoice::Number(scheme) => {
                e.set_child(Element::new("a:buAutoNum").with_attr("type", scheme.clone()), &PPR_ORDER);
                e.set_attr("marL", (342_900 + level * 457_200).to_string());
                e.set_attr("indent", "-342900");
            }
        }
    }

    /// The bullet the paragraph's own properties state, if any.
    pub fn bullet(&self) -> Option<BulletChoice> {
        let e = self.xml.as_ref()?;
        if e.child("buNone").is_some() {
            return Some(BulletChoice::None);
        }
        if let Some(n) = e.child("buAutoNum") {
            return Some(BulletChoice::Number(n.attr("type").unwrap_or("arabicPeriod").to_string()));
        }
        e.child("buChar").map(|c| BulletChoice::Char(c.attr("char").unwrap_or("\u{2022}").to_string()))
    }

    /// Line spacing as a multiple of single (1.0, 1.5, 2.0).
    pub fn set_line_spacing(&mut self, multiple: f64) {
        let e = self.element();
        let pct = Element::new("a:spcPct").with_attr("val", ((multiple * 100_000.0).round() as i64).to_string());
        e.set_child(Element::new("a:lnSpc").with_child(pct), &PPR_ORDER);
    }

    pub fn line_spacing(&self) -> Option<f64> {
        let v = self.xml.as_ref()?.find(&["lnSpc", "spcPct"])?.attr_i64("val")?;
        Some(v as f64 / 100_000.0)
    }

    /// Space before and after the paragraph, in points.
    pub fn set_spacing(&mut self, before: Option<f64>, after: Option<f64>) {
        let e = self.element();
        for (name, value) in [("spcBef", before), ("spcAft", after)] {
            match value {
                Some(points) => {
                    let pts = Element::new("a:spcPts").with_attr("val", ((points * 100.0).round() as i64).to_string());
                    e.set_child(Element::new(format!("a:{name}")).with_child(pts), &PPR_ORDER);
                }
                None => e.remove_children(&[name]),
            }
        }
    }

    pub fn spacing(&self) -> (Option<f64>, Option<f64>) {
        let read = |name: &str| {
            self.xml.as_ref().and_then(|e| e.find(&[name, "spcPts"])).and_then(|p| p.attr_i64("val")).map(|v| v as f64 / 100.0)
        };
        (read("spcBef"), read("spcAft"))
    }

    /// Move the paragraph a list level in or out. Margins the paragraph set
    /// itself are cleared, so the level's own take over.
    pub fn step_level(&mut self, by: i8) {
        self.level = (i16::from(self.level) + i16::from(by)).clamp(0, 8) as u8;
        if let Some(e) = self.xml.as_mut() {
            e.remove_attr("marL");
            e.remove_attr("indent");
        }
    }
}

/// Where a match was found: slide, shape, paragraph, and the character
/// range in that paragraph's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub slide: usize,
    pub shape: u32,
    pub paragraph: usize,
    pub start: usize,
    pub end: usize,
}

fn fold(text: &str, case: bool) -> Vec<char> {
    if case { text.chars().collect() } else { text.chars().flat_map(char::to_lowercase).collect() }
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every occurrence of `needle` in the slides' text (and notes when asked),
/// in reading order.
pub fn find_all(pres: &Presentation, needle: &str, match_case: bool, whole_words: bool) -> Vec<Found> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let n = fold(needle, match_case);
    for (si, slide) in pres.slides.iter().enumerate() {
        for shape in &slide.tree {
            let (Some(id), Some(body)) = (shape.id(), shape.text()) else { continue };
            for (pi, p) in body.paragraphs.iter().enumerate() {
                let original: Vec<char> = p.text().chars().collect();
                let h = fold(&p.text(), match_case);
                if h.len() != original.len() {
                    continue;
                }
                let mut i = 0;
                while i + n.len() <= h.len() {
                    if h[i..i + n.len()] == n[..] {
                        let ok = !whole_words
                            || ((i == 0 || !word_char(original[i - 1]))
                                && (i + n.len() == original.len() || !word_char(original[i + n.len()])));
                        if ok {
                            out.push(Found { slide: si, shape: id, paragraph: pi, start: i, end: i + n.len() });
                            i += n.len();
                            continue;
                        }
                    }
                    i += 1;
                }
            }
        }
    }
    out
}

/// Replace characters `start..end` of a paragraph with `with`, keeping the
/// run the replaced text started in (and its formatting).
pub fn replace_in(body: &mut TextBody, paragraph: usize, start: usize, end: usize, with: &str) {
    let Some(p) = body.paragraphs.get_mut(paragraph) else { return };
    let mut at = 0;
    let mut inserted = false;
    for run in &mut p.runs {
        let Run::Text { text, .. } = run else {
            at += run.text().chars().count();
            continue;
        };
        let len = text.chars().count();
        let (s, e) = (start.max(at), end.min(at + len));
        if s < e || (s == e && s >= at && s < at + len && start == end) {
            let chars: Vec<char> = text.chars().collect();
            let mut next: String = chars[..s - at].iter().collect();
            if !inserted {
                next.push_str(with);
                inserted = true;
            }
            next.extend(&chars[e - at..]);
            *text = next;
        }
        at += len;
    }
    if !inserted {
        let props = p.first_props();
        p.runs.push(Run::Text { props, text: with.to_string() });
    }
    p.runs.retain(|r| !matches!(r, Run::Text { text, .. } if text.is_empty()));
}

/// Replace every occurrence. Returns how many were replaced.
pub fn replace_all(pres: &mut Presentation, needle: &str, with: &str, match_case: bool, whole_words: bool) -> usize {
    let found = find_all(pres, needle, match_case, whole_words);
    // Back to front, so earlier offsets stay right.
    for f in found.iter().rev() {
        if let Some(body) = pres.slide_mut(f.slide).and_then(|s| s.shape_mut(f.shape)).and_then(Shape::text_mut) {
            replace_in(body, f.paragraph, f.start, f.end, with);
        }
    }
    found.len()
}

/// Put a theme's colours and fonts onto every master that uses theme
/// `index`, writing the theme part so the file carries it.
pub fn apply_theme(pres: &mut Presentation, index: usize, spec: &ThemeSpec) {
    let mut theme = spec.theme();
    let old = &pres.themes[index];
    theme.part.clone_from(&old.part);
    // Keep the old style lists: they belong to the file's look as much as
    // to its colours, and the built-in specs do not carry their own.
    theme.fill_styles.clone_from(&old.fill_styles);
    theme.background_fills.clone_from(&old.background_fills);
    theme.line_widths.clone_from(&old.line_widths);
    let element = crate::pptx::theme::write_theme(spec);
    if let Some(part) = &theme.part {
        pres.package.put(part, crate::xml::Document::new(element.clone()).to_bytes());
    }
    theme.xml = Some(element);
    pres.themes[index] = theme;
}

/// A theme's twelve colours as RGB, in [`crate::theme::SLOTS`] order.
pub fn theme_colours(pres: &Presentation, index: usize) -> [u32; 12] {
    let mut out = [0u32; 12];
    if let Some(theme) = pres.themes.get(index) {
        for (i, slot) in crate::theme::SLOTS.iter().enumerate() {
            out[i] = theme.colours.iter().find(|(k, _)| k == slot).map_or(0, |(_, c)| match &c.base {
                crate::theme::ColourBase::Srgb(v) => *v,
                crate::theme::ColourBase::System { last, name } => last.unwrap_or(if name == "window" { 0xFFFFFF } else { 0 }),
                _ => 0,
            });
        }
    }
    out
}

/// Change theme `index`'s colours and fonts in place, the rest of the theme
/// (its effects and fill styles) kept: Design > Variants, Colors, Fonts.
pub fn set_theme_look(pres: &mut Presentation, index: usize, colours: Option<[u32; 12]>, fonts: Option<(&str, &str)>) {
    let Some(theme) = pres.themes.get(index) else { return };
    let Some(mut root) = theme.xml.clone().or_else(|| theme.part.as_ref().and_then(|p| pres.package.xml(p).ok()).map(|d| d.root)) else { return };
    let theme = &mut pres.themes[index];
    let order = ["clrScheme", "fontScheme", "fmtScheme"];
    let elements = root.ensure_child("a:themeElements", &[]);
    if let Some(colours) = colours {
        let scheme = elements.ensure_child("a:clrScheme", &order);
        if scheme.attr("name").is_none() {
            scheme.set_attr("name", "Custom");
        }
        for (slot, rgb) in crate::theme::SLOTS.iter().zip(colours) {
            let e = scheme.ensure_child(&format!("a:{slot}"), &crate::theme::SLOTS);
            e.children = vec![Node::Element(Element::new("a:srgbClr").with_attr("val", format!("{rgb:06X}")))];
        }
        theme.colours = crate::theme::SLOTS.iter().zip(colours).map(|(k, v)| (k.to_string(), crate::theme::Colour::srgb(v))).collect();
    }
    if let Some((major, minor)) = fonts {
        let scheme = elements.ensure_child("a:fontScheme", &order);
        for (which, face) in [("a:majorFont", major), ("a:minorFont", minor)] {
            let font = scheme.ensure_child(which, &["majorFont", "minorFont"]);
            font.ensure_child("a:latin", &["latin", "ea", "cs", "font"]).set_attr("typeface", face);
        }
        theme.major_latin = major.to_string();
        theme.minor_latin = minor.to_string();
    }
    theme.xml = Some(root.clone());
    if let Some(part) = theme.part.clone() {
        pres.package.put(&part, crate::xml::Document::new(root).to_bytes());
    }
}

/// The variants of a palette Design > Variants offers: itself, the accents
/// turned one place, a dark version, and a quieter one.
pub fn variants(colours: [u32; 12]) -> [[u32; 12]; 4] {
    let mut turned = colours;
    turned[4..10].rotate_left(1);
    let mut dark = colours;
    dark.swap(0, 1);
    dark.swap(2, 3);
    let mix = |c: u32, with: u32, t: f64| {
        let ch = |v: u32, s: u32| ((((v >> s) & 0xFF) as f64) * (1.0 - t) + (((with >> s) & 0xFF) as f64) * t) as u32;
        (ch(c, 16) << 16) | (ch(c, 8) << 8) | ch(c, 0)
    };
    let mut quiet = colours;
    for c in &mut quiet[4..10] {
        *c = mix(*c, 0x808080, 0.45);
    }
    [colours, turned, dark, quiet]
}

/// Add a picture to a slide: the bytes become a media part, the slide gets
/// a relationship to it, and a picture shape fills `xfrm`. Returns the new
/// shape's id.
pub fn add_picture(pres: &mut Presentation, slide: usize, bytes: Vec<u8>, ext: &str, xfrm: Xfrm, name: &str) -> Option<u32> {
    let ext = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpe" => "jpeg".to_string(),
        other => other.to_string(),
    };
    let part = pres.free_part(&format!("ppt/media/image{{}}.{ext}"));
    pres.package.put(&part, bytes);
    let s = pres.slide_mut(slide)?;
    let rel = s.rels.add(rel_type::IMAGE, relative_target(&s.part, &part));
    let id = s.next_shape_id();
    s.tree.push(Shape::Pic(Pic {
        nv: NonVisual { id, name: format!("Picture {}", id.saturating_sub(1).max(1)), descr: Some(name.to_string()), ..NonVisual::default() },
        props: ShapeProps { xfrm: Some(xfrm), geometry: Some(crate::shape::Geometry::preset("rect")), ..ShapeProps::default() },
        embed: Some(rel),
        extras: None,
        xml: None,
    }));
    Some(id)
}

/// Put an image in the package and relate it to slide `slide`, giving the
/// relationship id: for a picture fill of a shape or a background.
pub fn add_image_rel(pres: &mut Presentation, slide: usize, bytes: Vec<u8>, ext: &str) -> Option<String> {
    let ext = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpe" => "jpeg".to_string(),
        other => other.to_string(),
    };
    let part = pres.free_part(&format!("ppt/media/image{{}}.{ext}"));
    pres.package.put(&part, bytes);
    let s = pres.slide_mut(slide)?;
    Some(s.rels.add(rel_type::IMAGE, relative_target(&s.part, &part)))
}

/// `a:blipFill` stretching the related image over the box.
pub fn picture_fill(rel: &str) -> crate::shape::Fill {
    let blip = Element::new("a:blip").with_attr("r:embed", rel);
    let mut stretch = Element::new("a:stretch");
    stretch.children.push(Node::Element(Element::new("a:fillRect")));
    let mut fill = Element::new("a:blipFill").with_attr("rotWithShape", "1");
    fill.children.push(Node::Element(blip));
    fill.children.push(Node::Element(stretch));
    crate::shape::Fill::Other(fill)
}

/// A two-stop linear gradient at `angle` degrees (0 runs left to right).
pub fn gradient_fill(from: &crate::theme::Colour, to: &crate::theme::Colour, angle: i32) -> crate::shape::Fill {
    let mut list = Element::new("a:gsLst");
    for (pos, c) in [(0, from), (100_000, to)] {
        let mut gs = Element::new("a:gs").with_attr("pos", pos.to_string());
        gs.children = crate::pptx::theme::solid_fill(c).children;
        list.children.push(Node::Element(gs));
    }
    let lin = Element::new("a:lin").with_attr("ang", (i64::from(angle.rem_euclid(360)) * 60_000).to_string()).with_attr("scaled", "0");
    let mut fill = Element::new("a:gradFill").with_attr("rotWithShape", "1");
    fill.children.push(Node::Element(list));
    fill.children.push(Node::Element(lin));
    crate::shape::Fill::Other(fill)
}

/// The Shape Effects presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Shadow,
    Glow,
    SoftEdges,
}

/// The children of `a:spPr`, in schema order.
const SPPR_ORDER: [&str; 13] =
    ["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "scene3d", "sp3d"];

/// Set a shape's effects to a preset, replacing what it had.
pub fn set_effect(props: &mut crate::shape::ShapeProps, effect: Effect) {
    let e = props.xml.get_or_insert_with(|| Element::new("p:spPr"));
    e.remove_children(&["effectLst", "effectDag"]);
    let colour = |hex: &str, alpha: i64| {
        let mut c = Element::new("a:srgbClr").with_attr("val", hex);
        c.children.push(Node::Element(Element::new("a:alpha").with_attr("val", alpha.to_string())));
        Node::Element(c)
    };
    let item = match effect {
        Effect::None => return,
        Effect::Shadow => {
            let mut sh = Element::new("a:outerShdw")
                .with_attr("blurRad", "50800")
                .with_attr("dist", "38100")
                .with_attr("dir", "2700000")
                .with_attr("algn", "tl")
                .with_attr("rotWithShape", "0");
            sh.children.push(colour("000000", 40_000));
            sh
        }
        Effect::Glow => {
            let mut g = Element::new("a:glow").with_attr("rad", "101600");
            g.children.push(colour("FFC000", 60_000));
            g
        }
        Effect::SoftEdges => Element::new("a:softEdge").with_attr("rad", "63500"),
    };
    let mut list = Element::new("a:effectLst");
    list.children.push(Node::Element(item));
    e.set_child(list, &SPPR_ORDER);
}

/// Which preset a shape's effects match, if any.
pub fn effect_of(props: &crate::shape::ShapeProps) -> Effect {
    let Some(list) = props.xml.as_ref().and_then(|e| e.child("effectLst")) else { return Effect::None };
    if list.child("outerShdw").is_some() {
        Effect::Shadow
    } else if list.child("glow").is_some() {
        Effect::Glow
    } else if list.child("softEdge").is_some() {
        Effect::SoftEdges
    } else {
        Effect::None
    }
}

/// The shapes the outline shows for a slide: its title placeholder and its
/// first body placeholder (or subtitle), by id.
pub fn outline_shapes(slide: &crate::presentation::Slide) -> (Option<u32>, Option<u32>) {
    let mut title = None;
    let mut body = None;
    for shape in &slide.tree {
        let (Some(ph), Shape::Sp(_)) = (shape.placeholder(), shape) else { continue };
        match ph.kind.as_str() {
            "title" | "ctrTitle" if title.is_none() => title = shape.id(),
            "body" | "obj" | "subTitle" | "" if body.is_none() => body = shape.id(),
            _ => {}
        }
    }
    (title, body)
}

/// The pixel size of a PNG, JPEG or GIF, read from its header.
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG") && bytes.len() >= 24 {
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if bytes.starts_with(b"GIF8") && bytes.len() >= 10 {
        return Some((u32::from(u16::from_le_bytes([bytes[6], bytes[7]])), u32::from(u16::from_le_bytes([bytes[8], bytes[9]]))));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            let len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                let h = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

/// A new table of `rows` by `cols` filling `xfrm`, in the default look
/// (header row, banded rows).
pub fn new_table(id: u32, rows: usize, cols: usize, xfrm: Xfrm) -> Shape {
    let rows = rows.clamp(1, 75);
    let cols = cols.clamp(1, 75);
    let col_w = xfrm.ext.cx.0 / cols as i64;
    let row_h = 370_840i64;
    let grid: String = (0..cols).map(|_| format!(r#"<a:gridCol w="{col_w}"/>"#)).collect();
    let cell = r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></a:txBody><a:tcPr/></a:tc>"#;
    let body: String = (0..rows).map(|_| format!(r#"<a:tr h="{row_h}">{}</a:tr>"#, cell.repeat(cols))).collect();
    let xml = format!(
        r#"<p:graphicFrame xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table {}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1" bandRow="1"/><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        id.saturating_sub(1).max(1),
        xfrm.off.x.0,
        xfrm.off.y.0,
        col_w * cols as i64,
        row_h * rows as i64
    );
    let mut e = crate::xml::parse(xml.as_bytes()).expect("built above").root;
    // The namespaces are declared on the slide; a frame carries none.
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    let shape = crate::pptx::shape::read_shape(&e);
    match shape {
        Shape::Frame(mut f) => {
            f.kind = FrameKind::Table;
            Shape::Frame(f)
        }
        other => other,
    }
}

/// A table's cells as text, row by row, read from its kept XML.
pub fn table_text(frame: &Frame) -> Vec<Vec<String>> {
    fn tbl(e: &Element) -> Option<&Element> {
        if crate::xml::local(&e.name) == "tbl" {
            return Some(e);
        }
        e.elements().find_map(tbl)
    }
    let Some(t) = tbl(&frame.xml) else { return Vec::new() };
    t.children_named("tr")
        .map(|tr| {
            tr.children_named("tc")
                .map(|tc| tc.child("txBody").map(|b| crate::pptx::text::read_text_body(b).plain_text()).unwrap_or_default())
                .collect()
        })
        .collect()
}

/// Set the text of one table cell.
pub fn set_table_cell(frame: &mut Frame, row: usize, col: usize, text: &str) -> bool {
    fn tbl(e: &mut Element) -> Option<&mut Element> {
        if crate::xml::local(&e.name) == "tbl" {
            return Some(e);
        }
        e.elements_mut().find_map(tbl)
    }
    let Some(t) = tbl(&mut frame.xml) else { return false };
    let Some(tr) = t.elements_mut().filter(|e| e.is("tr")).nth(row) else { return false };
    let Some(tc) = tr.elements_mut().filter(|e| e.is("tc")).nth(col) else { return false };
    let mut body = tc.child("txBody").map(crate::pptx::text::read_text_body).unwrap_or_else(TextBody::empty);
    body.set_plain_text(text);
    let written = crate::pptx::text::write_text_body(&body, "a:txBody");
    tc.children.retain(|n| !matches!(n, Node::Element(e) if e.is("txBody")));
    tc.children.insert(0, Node::Element(written));
    true
}

/// Add a row or column to a table, after `at`.
pub fn table_insert(frame: &mut Frame, row: bool, at: usize) {
    fn tbl(e: &mut Element) -> Option<&mut Element> {
        if crate::xml::local(&e.name) == "tbl" {
            return Some(e);
        }
        e.elements_mut().find_map(tbl)
    }
    let Some(t) = tbl(&mut frame.xml) else { return };
    let empty_cell = || {
        crate::xml::parse(br#"<a:tc xmlns:a="a"><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></a:txBody><a:tcPr/></a:tc>"#)
            .map(|d| {
                let mut e = d.root;
                e.attrs.clear();
                e
            })
            .expect("fixed markup")
    };
    if row {
        let rows: Vec<usize> = t.children.iter().enumerate().filter(|(_, n)| matches!(n, Node::Element(e) if e.is("tr"))).map(|(i, _)| i).collect();
        let Some(&source) = rows.get(at.min(rows.len().saturating_sub(1))) else { return };
        let Node::Element(model) = &t.children[source] else { return };
        let mut copy = model.clone();
        for tc in copy.elements_mut().filter(|e| e.is("tc")) {
            *tc = empty_cell();
        }
        let height = copy.attr_i64("h").unwrap_or(370_840);
        t.children.insert(source + 1, Node::Element(copy));
        if let Some(x) = frame.xfrm.as_mut() {
            x.ext.cy.0 += height;
        }
    } else {
        let width = t.find(&["tblGrid"]).and_then(|g| g.children_named("gridCol").nth(at)).and_then(|c| c.attr_i64("w")).unwrap_or(914_400);
        if let Some(grid) = t.child_mut("tblGrid") {
            let cols: Vec<usize> = grid.children.iter().enumerate().filter(|(_, n)| matches!(n, Node::Element(e) if e.is("gridCol"))).map(|(i, _)| i).collect();
            let pos = cols.get(at).map_or(grid.children.len(), |i| i + 1);
            grid.children.insert(pos, Node::Element(Element::new("a:gridCol").with_attr("w", width.to_string())));
        }
        for tr in t.elements_mut().filter(|e| e.is("tr")) {
            let cells: Vec<usize> = tr.children.iter().enumerate().filter(|(_, n)| matches!(n, Node::Element(e) if e.is("tc"))).map(|(i, _)| i).collect();
            let pos = cells.get(at).map_or(tr.children.len(), |i| i + 1);
            tr.children.insert(pos, Node::Element(empty_cell()));
        }
        if let Some(x) = frame.xfrm.as_mut() {
            x.ext.cx.0 += width;
        }
    }
    frame.table = tbl(&mut frame.xml).map(|t| crate::pptx::table::read_grid(t));
}

/// Remove a row or column of a table.
pub fn table_delete(frame: &mut Frame, row: bool, at: usize) {
    fn tbl(e: &mut Element) -> Option<&mut Element> {
        if crate::xml::local(&e.name) == "tbl" {
            return Some(e);
        }
        e.elements_mut().find_map(tbl)
    }
    let Some(t) = tbl(&mut frame.xml) else { return };
    let nth = |children: &Vec<Node>, name: &str, at: usize| {
        children.iter().enumerate().filter(|(_, n)| matches!(n, Node::Element(e) if e.is(name))).map(|(i, _)| i).nth(at)
    };
    if row {
        if t.children_named("tr").count() <= 1 {
            return;
        }
        if let Some(i) = nth(&t.children, "tr", at) {
            let h = match &t.children[i] {
                Node::Element(e) => e.attr_i64("h").unwrap_or(0),
                _ => 0,
            };
            t.children.remove(i);
            if let Some(x) = frame.xfrm.as_mut() {
                x.ext.cy.0 = (x.ext.cy.0 - h).max(0);
            }
        }
    } else {
        let Some(grid) = t.child_mut("tblGrid") else { return };
        if grid.children_named("gridCol").count() <= 1 {
            return;
        }
        let mut width = 0;
        if let Some(i) = nth(&grid.children, "gridCol", at) {
            if let Node::Element(e) = &grid.children[i] {
                width = e.attr_i64("w").unwrap_or(0);
            }
            grid.children.remove(i);
        }
        for tr in t.elements_mut().filter(|e| e.is("tr")) {
            if let Some(i) = nth(&tr.children, "tc", at) {
                tr.children.remove(i);
            }
        }
        if let Some(x) = frame.xfrm.as_mut() {
            x.ext.cx.0 = (x.ext.cx.0 - width).max(0);
        }
    }
    frame.table = tbl(&mut frame.xml).map(|t| crate::pptx::table::read_grid(t));
}

/// Turn the date, footer and slide number placeholders of every slide on or
/// off, as Header and Footer's Apply to All does. `footer` sets the footer
/// text when it is turned on.
pub fn header_footer(pres: &mut Presentation, only: Option<usize>, date: bool, number: bool, footer: Option<&str>, skip_title: bool) {
    let count = pres.slides.len();
    for index in 0..count {
        if only.is_some_and(|o| o != index) {
            continue;
        }
        let layout_tree = match pres.slide(index).and_then(|s| pres.layout_of(s)) {
            Some(layout) => layout.tree.clone(),
            None => continue,
        };
        let is_title = pres.layout_of(pres.slide(index).expect("in range")).is_some_and(|l| l.kind == "title");
        let slide = pres.slide_mut(index).expect("in range");
        for (kind, on) in [("dt", date), ("sldNum", number), ("ftr", footer.is_some())] {
            let on = on && !(skip_title && is_title);
            let has = slide.tree.iter().position(|s| s.placeholder().is_some_and(|p| p.kind == kind));
            match (on, has) {
                (true, None) => {
                    if let Some(source) = layout_tree.iter().find(|s| s.placeholder().is_some_and(|p| p.kind == kind)) {
                        let id = slide.next_shape_id();
                        let mut copy = crate::pptx::slide::placeholder_copy(source, id);
                        // Carry the layout's field, so the number or the date
                        // shows.
                        if let Some(body) = source.text() {
                            *copy.text_or_new().expect("a placeholder holds text") = TextBody {
                                body: Default::default(),
                                list_style: None,
                                paragraphs: body.paragraphs.clone(),
                                xml: None,
                            };
                        }
                        if kind == "ftr"
                            && let Some(text) = footer
                        {
                            copy.text_or_new().expect("text").set_plain_text(text);
                        }
                        slide.tree.push(copy);
                    }
                }
                (true, Some(at)) => {
                    if kind == "ftr"
                        && let Some(text) = footer
                        && let Some(body) = slide.tree[at].text_or_new()
                    {
                        body.set_plain_text(text);
                    }
                }
                (false, Some(at)) => {
                    slide.tree.remove(at);
                }
                (false, None) => {}
            }
        }
    }
}

/// Add a hyperlink relationship to a slide and return its id.
pub fn add_link(pres: &mut Presentation, slide: usize, target: &str) -> Option<String> {
    let s = pres.slide_mut(slide)?;
    if let Some(existing) = s.rels.items.iter().find(|r| r.external && r.target == target) {
        return Some(existing.id.clone());
    }
    let id = s.rels.free_id();
    s.rels.items.push(Rel {
        id: id.clone(),
        kind: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink".into(),
        target: target.to_string(),
        external: true,
    });
    Some(id)
}

/// Set (or clear, with `None`) the hyperlink on every run of a text body.
pub fn set_body_link(body: &mut TextBody, rel: Option<&str>) {
    body.restyle(&|props| {
        let e = props.xml.get_or_insert_with(|| Element::new("a:rPr"));
        e.remove_children(&["hlinkClick"]);
        if let Some(id) = rel {
            e.children.push(Node::Element(Element::new("a:hlinkClick").with_attr("r:id", id)));
        }
    });
}

/// The link target of a text body's first linked run.
pub fn body_link(pres: &Presentation, slide: usize, body: &TextBody) -> Option<String> {
    let id = body.paragraphs.iter().flat_map(|p| &p.runs).find_map(|r| {
        r.props().xml.as_ref().and_then(|x| x.child("hlinkClick")).and_then(|h| h.attr("r:id")).map(String::from)
    })?;
    pres.slide(slide)?.rels.get(&id).map(|r| r.target.clone())
}

/// Write the document properties into `docProps/core.xml`.
pub fn set_properties(pres: &mut Presentation, title: &str, author: &str, subject: &str, keywords: &str) {
    pres.props.title = title.to_string();
    pres.props.creator = author.to_string();
    let esc = |s: &str| crate::xml::escape(s, false);
    let now = "";
    let _ = now;
    let xml = format!(
        r#"{}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:subject>{}</dc:subject><dc:creator>{}</dc:creator><cp:keywords>{}</cp:keywords></cp:coreProperties>"#,
        crate::xml::STANDALONE,
        esc(title),
        esc(subject),
        esc(author),
        esc(keywords)
    );
    if pres.package.get("docProps/core.xml").is_some() {
        pres.package.put("docProps/core.xml", xml.into_bytes());
    }
}

/// A document property from `docProps/core.xml` by its local name.
pub fn property(pres: &Presentation, name: &str) -> String {
    pres.package
        .get("docProps/core.xml")
        .and_then(|b| crate::xml::parse(b).ok())
        .and_then(|d| d.root.child(name).map(Element::text))
        .unwrap_or_default()
}

/// Change the slide size, scaling every slide's shapes, layouts and masters
/// to fit, as PowerPoint's Ensure Fit does.
pub fn set_slide_size(pres: &mut Presentation, cx: i64, cy: i64) {
    let (ow, oh) = (pres.slide_size.cx.0 as f64, pres.slide_size.cy.0 as f64);
    if ow <= 0.0 || oh <= 0.0 {
        return;
    }
    let scale = (cx as f64 / ow).min(cy as f64 / oh);
    let (dx, dy) = ((cx as f64 - ow * scale) / 2.0, (cy as f64 - oh * scale) / 2.0);
    let map = |x: &mut Xfrm| {
        x.off.x.0 = (x.off.x.0 as f64 * scale + dx) as i64;
        x.off.y.0 = (x.off.y.0 as f64 * scale + dy) as i64;
        x.ext.cx.0 = (x.ext.cx.0 as f64 * scale) as i64;
        x.ext.cy.0 = (x.ext.cy.0 as f64 * scale) as i64;
    };
    let fix = |tree: &mut Vec<Shape>| {
        for shape in tree.iter_mut() {
            if let Some(Some(x)) = shape.xfrm_mut() {
                map(x);
            }
        }
    };
    for i in 0..pres.slides.len() {
        if let Some(slide) = pres.slide_mut(i) {
            fix(&mut slide.tree);
        }
    }
    pres.slide_size.cx.0 = cx;
    pres.slide_size.cy.0 = cy;
}

/// Bring a shape forward or back in its slide's stacking order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Front,
    Forward,
    Backward,
    Back,
}

pub fn reorder(tree: &mut Vec<Shape>, id: u32, order: Order) {
    let Some(at) = tree.iter().position(|s| s.id() == Some(id)) else { return };
    let shape = tree.remove(at);
    let to = match order {
        Order::Front => tree.len(),
        Order::Forward => (at + 1).min(tree.len()),
        Order::Backward => at.saturating_sub(1),
        Order::Back => 0,
    };
    tree.insert(to, shape);
}

/// Group shapes of a slide's tree into one group, in the place of the
/// topmost of them. Returns the group's id.
pub fn group(tree: &mut Vec<Shape>, ids: &[u32], next_id: u32) -> Option<u32> {
    let members: Vec<usize> = tree.iter().enumerate().filter(|(_, s)| s.id().is_some_and(|i| ids.contains(&i))).map(|(i, _)| i).collect();
    if members.len() < 2 {
        return None;
    }
    let boxes: Vec<Xfrm> = members.iter().filter_map(|&i| tree[i].xfrm().copied()).collect();
    if boxes.len() != members.len() {
        return None;
    }
    let x0 = boxes.iter().map(|b| b.off.x.0).min()?;
    let y0 = boxes.iter().map(|b| b.off.y.0).min()?;
    let x1 = boxes.iter().map(|b| b.off.x.0 + b.ext.cx.0).max()?;
    let y1 = boxes.iter().map(|b| b.off.y.0 + b.ext.cy.0).max()?;
    let at = *members.last()?;
    let mut children = Vec::new();
    for &i in members.iter().rev() {
        children.insert(0, tree.remove(i));
    }
    let mut x = Xfrm::new(x0, y0, x1 - x0, y1 - y0);
    x.child = Some((x.off, x.ext));
    let g = Shape::Group(crate::shape::Group {
        nv: NonVisual { id: next_id, name: format!("Group {}", next_id.saturating_sub(1).max(1)), ..NonVisual::default() },
        props: ShapeProps { xfrm: Some(x), ..ShapeProps::default() },
        children,
        xml: None,
    });
    let at = at + 1 - members.len();
    tree.insert(at.min(tree.len()), g);
    Some(next_id)
}

/// Break a group back into its shapes, placed where they showed.
pub fn ungroup(tree: &mut Vec<Shape>, id: u32) -> Vec<u32> {
    let Some(at) = tree.iter().position(|s| s.id() == Some(id)) else { return Vec::new() };
    let Shape::Group(g) = &tree[at] else { return Vec::new() };
    let Some(outer) = g.props.xfrm else { return Vec::new() };
    let (ch_off, ch_ext) = outer.child.unwrap_or((outer.off, outer.ext));
    let sx = if ch_ext.cx.0 != 0 { outer.ext.cx.0 as f64 / ch_ext.cx.0 as f64 } else { 1.0 };
    let sy = if ch_ext.cy.0 != 0 { outer.ext.cy.0 as f64 / ch_ext.cy.0 as f64 } else { 1.0 };
    let Shape::Group(g) = tree.remove(at) else { unreachable!() };
    let mut ids = Vec::new();
    for (k, mut child) in g.children.into_iter().enumerate() {
        if let Some(Some(x)) = child.xfrm_mut() {
            x.off.x.0 = outer.off.x.0 + ((x.off.x.0 - ch_off.x.0) as f64 * sx) as i64;
            x.off.y.0 = outer.off.y.0 + ((x.off.y.0 - ch_off.y.0) as f64 * sy) as i64;
            x.ext.cx.0 = (x.ext.cx.0 as f64 * sx) as i64;
            x.ext.cy.0 = (x.ext.cy.0 as f64 * sy) as i64;
        }
        ids.extend(child.id());
        tree.insert(at + k, child);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::blank;
    use crate::theme::BUILT_IN;

    fn deck_with_text(text: &str) -> Presentation {
        let mut pres = blank(&BUILT_IN[0]);
        pres.slide_mut(0).unwrap().tree[0].text_or_new().unwrap().set_plain_text(text);
        pres
    }

    #[test]
    fn find_respects_case_and_whole_words() {
        let pres = deck_with_text("Cat concatenate CAT");
        assert_eq!(find_all(&pres, "cat", false, false).len(), 3);
        assert_eq!(find_all(&pres, "cat", true, false).len(), 1);
        assert_eq!(find_all(&pres, "cat", false, true).len(), 2);
    }

    #[test]
    fn replace_all_replaces_and_keeps_the_rest() {
        let mut pres = deck_with_text("one two one");
        assert_eq!(replace_all(&mut pres, "one", "three", false, false), 2);
        assert_eq!(pres.slide(0).unwrap().tree[0].text().unwrap().plain_text(), "three two three");
    }

    #[test]
    fn a_picture_lands_in_the_package_and_survives_a_save() {
        let mut pres = blank(&BUILT_IN[0]);
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x02\0\0\0\x03rest".to_vec();
        assert_eq!(image_size(&png), Some((2, 3)));
        let id = add_picture(&mut pres, 0, png.clone(), "png", Xfrm::new(0, 0, 100, 100), "a.png").unwrap();
        let bytes = crate::pptx::write(&pres, crate::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        let slide = back.slide(0).unwrap();
        let Some(Shape::Pic(pic)) = slide.shape(id) else { panic!("picture kept") };
        let rel = slide.rels.get(pic.embed.as_deref().unwrap()).unwrap();
        let part = crate::pptx::package::resolve(&slide.part, &rel.target);
        assert_eq!(back.package.get(&part), Some(png.as_slice()));
    }

    #[test]
    fn a_new_table_reads_back_with_its_grid() {
        let mut pres = blank(&BUILT_IN[0]);
        let t = new_table(9, 3, 4, Xfrm::new(0, 0, 4_000_000, 1_000_000));
        pres.slide_mut(0).unwrap().tree.push(t);
        let bytes = crate::pptx::write(&pres, crate::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        let Some(Shape::Frame(f)) = back.slide(0).unwrap().shape(9) else { panic!("table kept") };
        assert_eq!(f.kind, FrameKind::Table);
        assert_eq!(f.table.as_ref().unwrap().columns.len(), 4);
        assert_eq!(table_text(f).len(), 3);
        let mut f = f.clone();
        assert!(set_table_cell(&mut f, 1, 2, "x"));
        assert_eq!(table_text(&f)[1][2], "x");
        table_insert(&mut f, true, 0);
        table_insert(&mut f, false, 3);
        assert_eq!(table_text(&f).len(), 4);
        assert_eq!(table_text(&f)[0].len(), 5);
        table_delete(&mut f, false, 0);
        assert_eq!(table_text(&f)[0].len(), 4);
    }

    #[test]
    fn bullets_and_spacing_round_trip_through_the_paragraph() {
        let mut p = ParaProps::default();
        p.set_bullet(&BulletChoice::Number("arabicPeriod".into()));
        assert_eq!(p.bullet(), Some(BulletChoice::Number("arabicPeriod".into())));
        p.set_line_spacing(1.5);
        assert_eq!(p.line_spacing(), Some(1.5));
        p.set_spacing(Some(6.0), None);
        assert_eq!(p.spacing(), (Some(6.0), None));
        p.set_bullet(&BulletChoice::None);
        assert_eq!(p.bullet(), Some(BulletChoice::None));
    }

    #[test]
    fn a_theme_change_is_written_into_the_file() {
        let mut pres = blank(&BUILT_IN[0]);
        apply_theme(&mut pres, 0, &BUILT_IN[2]);
        let bytes = crate::pptx::write(&pres, crate::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        assert_eq!(back.themes[0].name, BUILT_IN[2].name);
    }

    #[test]
    fn grouping_and_ungrouping_keep_where_shapes_are() {
        let mut tree = vec![
            crate::shape::new_preset(2, "rect", "Rectangle", Xfrm::new(100, 100, 200, 200)),
            crate::shape::new_preset(3, "ellipse", "Oval", Xfrm::new(500, 400, 100, 100)),
        ];
        let g = group(&mut tree, &[2, 3], 4).unwrap();
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].xfrm().unwrap().ext.cx.0, 500);
        let ids = ungroup(&mut tree, g);
        assert_eq!(ids, vec![2, 3]);
        assert_eq!(tree[1].xfrm().unwrap().off.x.0, 500);
    }

    #[test]
    fn footers_turn_on_and_off() {
        let mut pres = blank(&BUILT_IN[0]);
        let layout = pres.layouts()[1].0;
        pres.add_slide(layout, Some(0)).unwrap();
        header_footer(&mut pres, None, false, true, Some("Confidential"), true);
        assert!(!pres.slide(0).unwrap().tree.iter().any(|s| s.placeholder().is_some_and(|p| p.kind == "sldNum")));
        assert!(pres.slide(1).unwrap().tree.iter().any(|s| s.placeholder().is_some_and(|p| p.kind == "sldNum")));
        header_footer(&mut pres, None, false, false, None, false);
        assert!(!pres.slide(1).unwrap().tree.iter().any(|s| s.placeholder().is_some_and(|p| p.kind == "sldNum")));
    }

    #[test]
    fn theme_colours_and_fonts_change_and_survive_saving() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let mut colours = theme_colours(&pres, 0);
        assert_eq!(colours, crate::theme::BUILT_IN[0].colours);
        colours[4] = 0x123456;
        set_theme_look(&mut pres, 0, Some(colours), Some(("Liberation Serif", "DejaVu Sans")));
        let back = crate::pptx::read(&crate::pptx::write(&pres, crate::potx::DeckKind::Presentation).unwrap()).unwrap();
        assert_eq!(theme_colours(&back, 0)[4], 0x123456);
        assert_eq!(back.themes[0].major_latin, "Liberation Serif");
        assert_eq!(back.themes[0].minor_latin, "DejaVu Sans");
        assert_eq!(variants(colours)[2][0], colours[1]);
    }
}
