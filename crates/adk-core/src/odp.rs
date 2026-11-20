//! OpenDocument Presentation (.odp) read and write.
//!
//! Reading builds a presentation in the first built-in theme with a Blank
//! slide for each page, carrying the page size, text frames (paragraphs,
//! lists, bold, italic, underline, size, colour, font, alignment), shapes
//! (rectangles, ellipses and the common custom shapes, with their fill),
//! pictures and speaker notes. Writing goes the other way. What ODF has and
//! this model does not carry across (master drawings, animations, charts)
//! is left out either way; a table goes both ways as a table of its cells'
//! text, column widths and row heights, without cell styles or merges.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use crate::edit::BulletChoice;
use crate::pptx::package::resolve;
use crate::presentation::{LayoutRef, Presentation};
use crate::shape::{Fill, Geometry, Shape, Xfrm};
use crate::text::{Align, Paragraph, Run, RunProps, TextBody};
use crate::theme::{Colour, ColourBase};
use crate::units::{Emu, Hpt, Size};
use crate::xml::{Element, Node};

pub const MIME: &str = "application/vnd.oasis.opendocument.presentation";

/// An ODF length (`2.5cm`, `10mm`, `1in`, `12pt`) in EMU.
fn length(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(split);
    let n: f64 = number.trim().parse().ok()?;
    let per = match unit {
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "in" | "inch" => 914_400.0,
        "pt" => 12_700.0,
        "pc" => 152_400.0,
        "px" => 9_525.0,
        _ => return None,
    };
    Some((n * per).round() as i64)
}

/// A length for ODF, in inches to six places, which reads back to the same
/// EMU.
fn cm(emu: i64) -> String {
    format!("{:.6}in", emu as f64 / 914_400.0)
}

fn hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value.trim().trim_start_matches('#'), 16).ok()
}

fn preset_of(shape: &crate::shape::Sp) -> &str {
    match &shape.props.geometry {
        Some(Geometry::Preset { name, .. }) => name,
        _ => "rect",
    }
}

/// ODF custom shape types and the DrawingML presets they match.
const PRESETS: [(&str, &str); 16] = [
    ("rectangle", "rect"),
    ("round-rectangle", "roundRect"),
    ("ellipse", "ellipse"),
    ("circle", "ellipse"),
    ("isosceles-triangle", "triangle"),
    ("right-triangle", "rtTriangle"),
    ("diamond", "diamond"),
    ("pentagon", "pentagon"),
    ("hexagon", "hexagon"),
    ("octagon", "octagon"),
    ("star5", "star5"),
    ("right-arrow", "rightArrow"),
    ("left-arrow", "leftArrow"),
    ("up-arrow", "upArrow"),
    ("down-arrow", "downArrow"),
    ("heart", "heart"),
];

// ------------------------------------------------------------------ reading

#[derive(Debug, Clone, Default)]
struct Look {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: bool,
    size: Option<f64>,
    colour: Option<u32>,
    font: Option<String>,
    align: Option<Align>,
    fill: Option<Option<u32>>,
}

impl Look {
    fn over(&self, base: &Look) -> Look {
        Look {
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline || base.underline,
            size: self.size.or(base.size),
            colour: self.colour.or(base.colour),
            font: self.font.clone().or_else(|| base.font.clone()),
            align: self.align.or(base.align),
            fill: self.fill.or(base.fill),
        }
    }
}

fn styles_in(e: &Element, into: &mut HashMap<String, Look>) {
    if e.name == "style:style" {
        let mut look = Look::default();
        for p in e.elements() {
            match p.name.as_str() {
                "style:text-properties" => {
                    look.bold = p.attr("fo:font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
                    look.italic = p.attr("fo:font-style").map(|s| s == "italic" || s == "oblique");
                    look.underline = p.attr("style:text-underline-style").is_some_and(|u| u != "none");
                    look.size = p.attr("fo:font-size").and_then(length).map(|emu| emu as f64 / 12_700.0);
                    look.colour = p.attr("fo:color").and_then(hex);
                    look.font = p.attr("fo:font-family").or(p.attr("style:font-name")).map(|f| f.trim_matches('\'').to_string());
                }
                "style:paragraph-properties" => {
                    look.align = p.attr("fo:text-align").map(|a| match a {
                        "center" => Align::Centre,
                        "end" | "right" => Align::Right,
                        "justify" => Align::Justify,
                        _ => Align::Left,
                    });
                }
                "style:graphic-properties" => {
                    look.fill = match p.attr("draw:fill") {
                        Some("none") => Some(None),
                        Some("solid") => Some(p.attr("draw:fill-color").and_then(hex)),
                        _ => p.attr("draw:fill-color").and_then(hex).map(Some),
                    };
                }
                _ => {}
            }
        }
        if let Some(parent) = e.attr("style:parent-style-name").and_then(|p| into.get(p)).cloned() {
            look = look.over(&parent);
        }
        if let Some(name) = e.attr("style:name") {
            into.insert(name.to_string(), look);
        }
        return;
    }
    for c in e.elements() {
        styles_in(c, into);
    }
}

fn find<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    if e.name == name {
        return Some(e);
    }
    e.elements().find_map(|c| find(c, name))
}

struct Reader<'a> {
    styles: HashMap<String, Look>,
    files: &'a HashMap<String, Vec<u8>>,
    /// Table column widths and row heights, by style name.
    sizes: HashMap<String, i64>,
}

/// `style:column-width` and `style:row-height` of the table styles under `e`.
fn table_sizes(e: &Element, into: &mut HashMap<String, i64>) {
    if e.name == "style:style"
        && let Some(name) = e.attr("style:name")
    {
        let size = e
            .child("style:table-column-properties")
            .and_then(|p| p.attr("style:column-width"))
            .or_else(|| e.child("style:table-row-properties").and_then(|p| p.attr("style:row-height").or(p.attr("style:min-row-height"))))
            .and_then(length);
        if let Some(size) = size {
            into.insert(name.to_string(), size);
        }
    }
    for c in e.elements() {
        table_sizes(c, into);
    }
}

/// The `a:tbl` in a table frame's kept XML.
fn tbl_mut(e: &mut Element) -> Option<&mut Element> {
    if crate::xml::local(&e.name) == "tbl" {
        return Some(e);
    }
    e.elements_mut().find_map(tbl_mut)
}

fn tbl(e: &Element) -> Option<&Element> {
    if crate::xml::local(&e.name) == "tbl" {
        return Some(e);
    }
    e.elements().find_map(tbl)
}

impl Reader<'_> {
    fn look(&self, name: Option<&str>) -> Look {
        name.and_then(|n| self.styles.get(n)).cloned().unwrap_or_default()
    }

    fn props(look: &Look) -> RunProps {
        RunProps {
            bold: look.bold.filter(|b| *b),
            italic: look.italic.filter(|i| *i),
            underline: look.underline.then(|| "sng".to_string()),
            size: look.size.map(|pt| Hpt((pt * 100.0).round() as i32)),
            colour: look.colour.map(Colour::srgb),
            latin: look.font.clone(),
            ..RunProps::default()
        }
    }

    fn runs(&self, e: &Element, look: &Look, out: &mut Vec<Run>) {
        for node in &e.children {
            match node {
                Node::Text(t) if !t.is_empty() => out.push(Run::Text { props: Self::props(look), text: t.clone() }),
                Node::Element(c) => match c.name.as_str() {
                    "text:span" | "text:a" => self.runs(c, &self.look(c.attr("text:style-name")).over(look), out),
                    "text:s" => {
                        let n = c.attr_i64("text:c").unwrap_or(1).max(1) as usize;
                        out.push(Run::Text { props: Self::props(look), text: " ".repeat(n) });
                    }
                    "text:tab" => out.push(Run::Text { props: Self::props(look), text: "\t".into() }),
                    "text:line-break" => out.push(Run::Break { props: Self::props(look) }),
                    _ => self.runs(c, look, out),
                },
                _ => {}
            }
        }
    }

    fn paragraphs(&self, e: &Element, base: &Look, level: u8, out: &mut Vec<Paragraph>) {
        for c in e.elements() {
            match c.name.as_str() {
                "text:p" | "text:h" => {
                    let look = self.look(c.attr("text:style-name")).over(base);
                    let mut p = Paragraph::default();
                    self.runs(c, &look, &mut p.runs);
                    p.props.align = look.align;
                    if level > 0 {
                        p.props.level = level - 1;
                        p.props.set_bullet(&BulletChoice::Char("\u{2022}".into()));
                    }
                    p.end = Some(Self::props(&look));
                    out.push(p);
                }
                "text:list" => {
                    let look = self.look(c.attr("text:style-name")).over(base);
                    self.paragraphs(c, &look, level + 1, out);
                }
                "text:list-item" | "text:list-header" => self.paragraphs(c, base, level, out),
                _ => {}
            }
        }
    }

    fn body(&self, e: &Element, base: &Look) -> TextBody {
        let mut body = TextBody::empty();
        let mut paragraphs = Vec::new();
        self.paragraphs(e, base, 0, &mut paragraphs);
        if !paragraphs.is_empty() {
            body.paragraphs = paragraphs;
        }
        body.body.wrap = Some(true);
        body
    }

    fn xfrm(e: &Element) -> Xfrm {
        let get = |k: &str| e.attr(k).and_then(length).unwrap_or(0);
        Xfrm::new(get("svg:x"), get("svg:y"), get("svg:width").max(12_700), get("svg:height").max(12_700))
    }

    /// The size a presentation placeholder class takes when its style does
    /// not say.
    fn class_look(class: Option<&str>) -> Look {
        let size = match class {
            Some("title") => 40.0,
            Some("subtitle") | Some("outline") => 24.0,
            Some("notes") => 12.0,
            _ => 18.0,
        };
        Look { size: Some(size), ..Look::default() }
    }

    /// `table:table` as a table frame: its cells' text, column widths and
    /// row heights (or the frame's, shared out, where styles do not say).
    fn table(&self, table: &Element, id: u32, xfrm: Xfrm) -> Option<Shape> {
        let mut columns: Vec<Option<i64>> = Vec::new();
        for c in table.elements().filter(|c| c.name == "table:table-column") {
            let repeat = c.attr("table:number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).min(75);
            let width = c.attr("table:style-name").and_then(|n| self.sizes.get(n).copied());
            columns.extend(std::iter::repeat_n(width, repeat));
        }
        let rows: Vec<&Element> = table
            .elements()
            .flat_map(|e| if e.name == "table:table-header-rows" || e.name == "table:table-rows" { e.elements().collect::<Vec<_>>() } else { vec![e] })
            .filter(|e| e.name == "table:table-row")
            .collect();
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                r.elements()
                    .filter(|c| c.name == "table:table-cell" || c.name == "table:covered-table-cell")
                    .map(|c| self.body(c, &Look::default()).plain_text())
                    .collect()
            })
            .collect();
        let cols = cells.iter().map(Vec::len).max().unwrap_or(0).max(columns.len());
        if rows.is_empty() || cols == 0 {
            return None;
        }
        let Shape::Frame(mut frame) = crate::edit::new_table(id, rows.len(), cols, xfrm) else { return None };
        let even_w = xfrm.ext.cx.0 / cols as i64;
        let even_h = (xfrm.ext.cy.0 / rows.len() as i64).max(1);
        let widths: Vec<i64> = (0..cols).map(|i| columns.get(i).copied().flatten().unwrap_or(even_w)).collect();
        let heights: Vec<i64> = rows.iter().map(|r| r.attr("table:style-name").and_then(|n| self.sizes.get(n).copied()).unwrap_or(even_h)).collect();
        let t = tbl_mut(&mut frame.xml)?;
        if let Some(grid) = t.child_mut("tblGrid") {
            for (g, w) in grid.elements_mut().zip(&widths) {
                g.set_attr("w", w.to_string());
            }
        }
        for (tr, h) in t.elements_mut().filter(|e| e.is("tr")).zip(&heights) {
            tr.set_attr("h", h.to_string());
        }
        for (r, row) in cells.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                if !text.is_empty() {
                    crate::edit::set_table_cell(&mut frame, r, c, text);
                }
            }
        }
        let mut size = xfrm;
        size.ext.cx = Emu(widths.iter().sum());
        size.ext.cy = Emu(heights.iter().sum());
        if let Some(ext) = frame.xml.child_mut("xfrm").and_then(|x| x.child_mut("ext")) {
            ext.set_attr("cx", size.ext.cx.0.to_string());
            ext.set_attr("cy", size.ext.cy.0.to_string());
        }
        let mut shape = crate::pptx::shape::read_shape(&frame.xml);
        if let Shape::Frame(f) = &mut shape {
            f.kind = crate::shape::FrameKind::Table;
        }
        Some(shape)
    }

    fn shapes(&self, parent: &Element, pres: &mut Presentation, slide: usize) {
        for e in parent.elements() {
            let style = self.look(e.attr("draw:style-name").or(e.attr("presentation:style-name")));
            let text_look = style.over(&Self::class_look(e.attr("presentation:class")));
            match e.name.as_str() {
                "draw:g" => self.shapes(e, pres, slide),
                "draw:frame" => {
                    let xfrm = Self::xfrm(e);
                    if let Some(href) = e.child("draw:image").and_then(|i| i.attr("xlink:href"))
                        && let Some(bytes) = self.files.get(href.trim_start_matches("./"))
                        && crate::edit::image_size(bytes).is_some()
                    {
                        let ext = href.rsplit('.').next().unwrap_or("png").to_string();
                        crate::edit::add_picture(pres, slide, bytes.clone(), &ext, xfrm, href);
                        continue;
                    }
                    if let Some(table) = e.child("table:table") {
                        if let Some(s) = pres.slide_mut(slide)
                            && let Some(shape) = self.table(table, s.next_shape_id(), xfrm)
                        {
                            s.tree.push(shape);
                        }
                        continue;
                    }
                    let Some(tb) = e.child("draw:text-box") else { continue };
                    let Some(s) = pres.slide_mut(slide) else { continue };
                    let mut shape = crate::shape::new_text_box(s.next_shape_id(), xfrm);
                    if let Shape::Sp(sp) = &mut shape {
                        let mut body = self.body(tb, &text_look);
                        body.body.autofit = None;
                        sp.text = Some(body);
                        if let Some(Some(rgb)) = style.fill {
                            sp.props.fill = Some(Fill::Solid(Colour::srgb(rgb)));
                        }
                    }
                    s.tree.push(shape);
                }
                "draw:custom-shape" | "draw:rect" | "draw:ellipse" | "draw:circle" => {
                    let fallback = if matches!(e.name.as_str(), "draw:ellipse" | "draw:circle") { "ellipse" } else { "rectangle" };
                    let kind = e.child("draw:enhanced-geometry").and_then(|g| g.attr("draw:type")).unwrap_or(fallback);
                    let preset = PRESETS.iter().find(|(odf, _)| *odf == kind).map_or("rect", |(_, p)| p);
                    let Some(s) = pres.slide_mut(slide) else { continue };
                    let mut shape = crate::shape::new_preset(s.next_shape_id(), preset, "Shape", Self::xfrm(e));
                    if let Shape::Sp(sp) = &mut shape {
                        let fill = style.fill.unwrap_or(Some(0x729FCF));
                        sp.props.fill = Some(fill.map_or(Fill::None, |rgb| Fill::Solid(Colour::srgb(rgb))));
                        let mut body = self.body(e, &text_look);
                        body.body.anchor = Some(crate::text::Anchor::Middle);
                        for p in &mut body.paragraphs {
                            p.props.align.get_or_insert(Align::Centre);
                        }
                        sp.text = Some(body);
                    }
                    s.tree.push(shape);
                }
                _ => {}
            }
        }
    }
}

fn unzip(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not an OpenDocument file: {e}"))?;
    let mut files = HashMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let name = f.name().map_err(|e| e.to_string())?.to_string();
        files.insert(name, data);
    }
    Ok(files)
}

/// Read an .odp file.
pub fn read(bytes: &[u8]) -> Result<Presentation, String> {
    let files = unzip(bytes)?;
    let content = files.get("content.xml").ok_or("the file has no content.xml")?;
    let content = crate::xml::parse(content).map_err(|e| format!("content.xml: {e:?}"))?.root;
    let styles_doc = files.get("styles.xml").and_then(|b| crate::xml::parse(b).ok()).map(|d| d.root);

    let mut styles = HashMap::new();
    if let Some(s) = &styles_doc {
        styles_in(s, &mut styles);
    }
    styles_in(&content, &mut styles);

    let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
    if let Some(props) = styles_doc.as_ref().and_then(|s| find(s, "style:page-layout")).and_then(|l| l.child("style:page-layout-properties"))
        && let (Some(w), Some(h)) = (props.attr("fo:page-width").and_then(length), props.attr("fo:page-height").and_then(length))
    {
        pres.slide_size = Size { cx: Emu(w), cy: Emu(h) };
    }
    let blank = pres.layouts().into_iter().find(|(_, name)| name == "Blank").map_or(LayoutRef { master: 0, layout: 0 }, |(r, _)| r);
    let mut sizes = HashMap::new();
    if let Some(s) = &styles_doc {
        table_sizes(s, &mut sizes);
    }
    table_sizes(&content, &mut sizes);
    let reader = Reader { styles, files: &files, sizes };
    let presentation = find(&content, "office:presentation").ok_or("the file holds no presentation")?;
    let pages: Vec<&Element> = presentation.elements().filter(|e| e.name == "draw:page").collect();
    for page in &pages {
        let at = pres.slides.len().checked_sub(1);
        let index = pres.add_slide(blank, at).map_err(|e| format!("{e:?}"))?;
        if let Some(s) = pres.slide_mut(index) {
            s.name = page.attr("draw:name").filter(|n| !n.starts_with("page")).map(String::from);
            s.hidden = page.attr("draw:style-name").and_then(|n| find(&content, "office:automatic-styles").and_then(|a| {
                a.elements().find(|st| st.attr("style:name") == Some(n)).and_then(|st| st.child("style:drawing-page-properties")).and_then(|p| p.attr("presentation:visibility"))
            })) == Some("hidden");
        }
        reader.shapes(page, &mut pres, index);
        if let Some(notes) = page.child("presentation:notes") {
            let text: Vec<String> = notes
                .elements()
                .filter(|f| f.attr("presentation:class") == Some("notes"))
                .filter_map(|f| f.child("draw:text-box"))
                .map(|tb| reader.body(tb, &Look::default()).plain_text())
                .collect();
            let text = text.join("\n");
            if !text.trim().is_empty() {
                let _ = pres.set_notes(index, &text);
            }
        }
    }
    // The blank deck's own title slide goes, once the pages are in.
    if !pages.is_empty() {
        let _ = pres.delete_slide(0);
    }
    pres.sections.clear();
    Ok(pres)
}

// ------------------------------------------------------------------ writing

/// The colour `c` comes to in the slide's theme, with the light and dark
/// transforms applied.
fn rgb(pres: &Presentation, slide: usize, c: &Colour) -> u32 {
    let base = match &c.base {
        ColourBase::Srgb(v) => *v,
        ColourBase::System { last, .. } => last.unwrap_or(0),
        ColourBase::Preset(name) if name == "white" => 0xFFFFFF,
        ColourBase::Scheme(slot) => {
            let slot = match slot.as_str() {
                "tx1" => "dk1",
                "bg1" => "lt1",
                "tx2" => "dk2",
                "bg2" => "lt2",
                "phClr" => "accent1",
                s => s,
            };
            pres.slide(slide)
                .and_then(|s| pres.theme_of(s))
                .and_then(|t| t.colours.iter().find(|(k, _)| k == slot))
                .map(|(_, c)| rgb(pres, slide, c))
                .unwrap_or(0)
        }
        _ => 0,
    };
    let mut channels = [(base >> 16) as f64, ((base >> 8) & 0xFF) as f64, (base & 0xFF) as f64];
    for (name, value) in &c.transforms {
        let v = value.unwrap_or(0) as f64 / 100_000.0;
        for ch in &mut channels {
            *ch = match name.as_str() {
                "lumMod" | "shade" => *ch * v,
                "lumOff" => *ch + 255.0 * v,
                "tint" => *ch + (255.0 - *ch) * (1.0 - v),
                _ => *ch,
            };
        }
    }
    let [r, g, b] = channels.map(|c| c.clamp(0.0, 255.0) as u32);
    (r << 16) | (g << 8) | b
}

struct Writer<'a> {
    pres: &'a Presentation,
    styles: Vec<Element>,
    pictures: Vec<(String, Vec<u8>)>,
}

impl Writer<'_> {
    fn style(&mut self, family: &str, props: Element) -> String {
        let name = format!("a{}", self.styles.len() + 1);
        self.styles.push(Element::new("style:style").with_attr("style:name", name.clone()).with_attr("style:family", family).with_child(props));
        name
    }

    fn text(&mut self, slide: usize, body: &TextBody, into: &mut Element) {
        for p in &body.paragraphs {
            let align = match p.props.align {
                Some(Align::Centre) => "center",
                Some(Align::Right) => "end",
                Some(Align::Justify) | Some(Align::Distributed) => "justify",
                _ => "start",
            };
            let pstyle = self.style("paragraph", Element::new("style:paragraph-properties").with_attr("fo:text-align", align));
            let mut para = Element::new("text:p").with_attr("text:style-name", pstyle);
            for run in &p.runs {
                match run {
                    Run::Text { props, text } | Run::Field { props, text, .. } => {
                        let mut tp = Element::new("style:text-properties");
                        if let Some(size) = props.size {
                            tp.set_attr("fo:font-size", format!("{}pt", size.points()));
                        }
                        if props.bold == Some(true) {
                            tp.set_attr("fo:font-weight", "bold");
                        }
                        if props.italic == Some(true) {
                            tp.set_attr("fo:font-style", "italic");
                        }
                        if props.underline.as_deref().is_some_and(|u| u != "none") {
                            tp.set_attr("style:text-underline-style", "solid");
                        }
                        if let Some(c) = &props.colour {
                            tp.set_attr("fo:color", format!("#{:06X}", rgb(self.pres, slide, c)));
                        }
                        if let Some(font) = props.latin.as_deref().filter(|f| !f.starts_with('+')) {
                            tp.set_attr("fo:font-family", font);
                        }
                        let tstyle = self.style("text", tp);
                        para.children.push(Node::Element(Element::new("text:span").with_attr("text:style-name", tstyle).with_text(text.clone())));
                    }
                    Run::Break { .. } => para.children.push(Node::Element(Element::new("text:line-break"))),
                    _ => {}
                }
            }
            let bulleted = p.props.bullet().is_some_and(|b| b != BulletChoice::None);
            if bulleted || p.props.level > 0 {
                // A list nested once per level, as ODF writes outline levels.
                let mut item = para;
                for _ in 0..=p.props.level {
                    item = Element::new("text:list").with_child(Element::new("text:list-item").with_child(item));
                }
                into.children.push(Node::Element(item));
            } else {
                into.children.push(Node::Element(para));
            }
        }
    }

    /// The box of `shape` on slide `index`, falling back on the layout's or
    /// master's placeholder of the same kind.
    fn place(&self, index: usize, shape: &Shape) -> Option<Xfrm> {
        if let Some(x) = shape.xfrm() {
            return Some(*x);
        }
        let ph = shape.placeholder()?;
        let slide = self.pres.slide(index)?;
        let same = |s: &&Shape| {
            s.placeholder().is_some_and(|p| {
                (ph.idx.is_some() && p.idx == ph.idx) || p.kind == ph.kind || (ph.is_title() && p.is_title()) || (ph.kind == "obj" && p.kind == "body")
            })
        };
        let layout = self.pres.layout_of(slide).and_then(|l| l.tree.iter().find(same)).and_then(|s| s.xfrm().copied());
        layout.or_else(|| self.pres.master_of(slide).and_then(|m| m.tree.iter().find(same)).and_then(|s| s.xfrm().copied()))
    }

    fn shape(&mut self, index: usize, shape: &Shape, page: &mut Element) {
        if let Shape::Group(g) = shape {
            for c in &g.children {
                self.shape(index, c, page);
            }
            return;
        }
        let Some(x) = self.place(index, shape) else { return };
        let at = |e: Element| e.with_attr("svg:x", cm(x.off.x.0)).with_attr("svg:y", cm(x.off.y.0)).with_attr("svg:width", cm(x.ext.cx.0)).with_attr("svg:height", cm(x.ext.cy.0));
        match shape {
            Shape::Pic(pic) => {
                let Some(slide) = self.pres.slide(index) else { return };
                let Some(rel) = pic.embed.as_deref().and_then(|r| slide.rels.get(r)) else { return };
                let part = resolve(&slide.part, &rel.target);
                let Some(bytes) = self.pres.package.get(&part) else { return };
                let ext = part.rsplit('.').next().unwrap_or("png").to_ascii_lowercase();
                let name = format!("Pictures/image{}.{ext}", self.pictures.len() + 1);
                self.pictures.push((name.clone(), bytes.to_vec()));
                let image = Element::new("draw:image")
                    .with_attr("xlink:href", name)
                    .with_attr("xlink:type", "simple")
                    .with_attr("xlink:show", "embed")
                    .with_attr("xlink:actuate", "onLoad");
                page.children.push(Node::Element(at(Element::new("draw:frame")).with_child(image)));
            }
            Shape::Sp(sp) | Shape::Connector(sp) => {
                let fill = match &sp.props.fill {
                    Some(Fill::Solid(c)) => Some(rgb(self.pres, index, c)),
                    Some(Fill::None) => None,
                    _ => sp.style.as_ref().filter(|s| s.fill.idx > 0).and_then(|s| s.fill.colour.as_ref()).map(|c| rgb(self.pres, index, c)),
                };
                let plain_box = sp.nv.text_box || sp.nv.placeholder.is_some() || sp.style.is_none();
                let mut gp = Element::new("style:graphic-properties");
                match fill {
                    Some(c) => {
                        gp.set_attr("draw:fill", "solid");
                        gp.set_attr("draw:fill-color", format!("#{c:06X}"));
                    }
                    None => gp.set_attr("draw:fill", "none"),
                }
                if plain_box {
                    gp.set_attr("draw:stroke", "none");
                }
                let style = self.style("graphic", gp);
                if plain_box {
                    let mut tb = Element::new("draw:text-box");
                    if let Some(body) = &sp.text {
                        self.text(index, body, &mut tb);
                    }
                    let mut frame = at(Element::new("draw:frame")).with_attr("draw:style-name", style);
                    if let Some(ph) = &sp.nv.placeholder {
                        let class = if ph.is_title() {
                            "title"
                        } else if ph.kind == "subTitle" {
                            "subtitle"
                        } else {
                            "outline"
                        };
                        frame.set_attr("presentation:class", class);
                    }
                    page.children.push(Node::Element(frame.with_child(tb)));
                } else {
                    let preset = preset_of(sp);
                    let kind = PRESETS.iter().find(|(_, p)| *p == preset).map_or("rectangle", |(odf, _)| odf);
                    let mut e = at(Element::new("draw:custom-shape")).with_attr("draw:style-name", style);
                    if let Some(body) = &sp.text {
                        self.text(index, body, &mut e);
                    }
                    e.children.push(Node::Element(Element::new("draw:enhanced-geometry").with_attr("svg:viewBox", "0 0 21600 21600").with_attr("draw:type", kind)));
                    page.children.push(Node::Element(e));
                }
            }
            Shape::Frame(f) => {
                let rows = crate::edit::table_text(f);
                if rows.is_empty() {
                    return;
                }
                let grid = tbl(&f.xml);
                let widths: Vec<i64> = grid.and_then(|t| t.child("tblGrid")).map(|g| g.elements().filter_map(|c| c.attr_i64("w")).collect()).unwrap_or_default();
                let heights: Vec<i64> = grid.map(|t| t.children_named("tr").filter_map(|r| r.attr_i64("h")).collect()).unwrap_or_default();
                let mut table = Element::new("table:table");
                let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
                for c in 0..cols {
                    let mut column = Element::new("table:table-column");
                    if let Some(w) = widths.get(c) {
                        let name = self.style("table-column", Element::new("style:table-column-properties").with_attr("style:column-width", cm(*w)));
                        column.set_attr("table:style-name", name);
                    }
                    table.children.push(Node::Element(column));
                }
                for (r, row) in rows.iter().enumerate() {
                    let mut tr = Element::new("table:table-row");
                    if let Some(h) = heights.get(r) {
                        let name = self.style("table-row", Element::new("style:table-row-properties").with_attr("style:row-height", cm(*h)));
                        tr.set_attr("table:style-name", name);
                    }
                    for c in 0..cols {
                        let text = row.get(c).map(String::as_str).unwrap_or("");
                        let mut cell = Element::new("table:table-cell");
                        for line in text.split('\n') {
                            cell.children.push(Node::Element(Element::new("text:p").with_text(line)));
                        }
                        tr.children.push(Node::Element(cell));
                    }
                    table.children.push(Node::Element(tr));
                }
                page.children.push(Node::Element(at(Element::new("draw:frame")).with_child(table)));
            }
            _ => {}
        }
    }
}

const NS: [(&str, &str); 10] = [
    ("xmlns:office", "urn:oasis:names:tc:opendocument:xmlns:office:1.0"),
    ("xmlns:style", "urn:oasis:names:tc:opendocument:xmlns:style:1.0"),
    ("xmlns:text", "urn:oasis:names:tc:opendocument:xmlns:text:1.0"),
    ("xmlns:draw", "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"),
    ("xmlns:fo", "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"),
    ("xmlns:svg", "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"),
    ("xmlns:presentation", "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"),
    ("xmlns:xlink", "http://www.w3.org/1999/xlink"),
    ("xmlns:table", "urn:oasis:names:tc:opendocument:xmlns:table:1.0"),
    ("xmlns:dc", "http://purl.org/dc/elements/1.1/"),
];

fn root(name: &str) -> Element {
    let mut e = Element::new(name).with_attr("office:version", "1.3");
    for (k, v) in NS {
        e.set_attr(k, v);
    }
    e
}

/// Write the presentation as an .odp file.
pub fn write(pres: &Presentation) -> Result<Vec<u8>, String> {
    let mut w = Writer { pres, styles: Vec::new(), pictures: Vec::new() };
    let mut body = Element::new("office:presentation");
    for (index, slide) in pres.slides.iter().enumerate() {
        let mut page = Element::new("draw:page")
            .with_attr("draw:name", slide.name.clone().unwrap_or_else(|| format!("page{}", index + 1)))
            .with_attr("draw:master-page-name", "Default");
        if slide.hidden {
            let style = w.style("drawing-page", Element::new("style:drawing-page-properties").with_attr("presentation:visibility", "hidden"));
            page.set_attr("draw:style-name", style);
        }
        for shape in &slide.tree {
            w.shape(index, shape, &mut page);
        }
        let notes = slide.notes_text();
        if !notes.trim().is_empty() {
            let mut tb = Element::new("draw:text-box");
            for line in notes.lines() {
                tb.children.push(Node::Element(Element::new("text:p").with_text(line)));
            }
            let (sw, sh) = (pres.slide_size.cx.0, pres.slide_size.cy.0);
            let frame = Element::new("draw:frame")
                .with_attr("presentation:class", "notes")
                .with_attr("svg:x", cm(sw / 10))
                .with_attr("svg:y", cm(sh))
                .with_attr("svg:width", cm(sw * 8 / 10))
                .with_attr("svg:height", cm(sh))
                .with_child(tb);
            page.children.push(Node::Element(Element::new("presentation:notes").with_child(frame)));
        }
        body.children.push(Node::Element(page));
    }
    let mut automatic = Element::new("office:automatic-styles");
    automatic.children.extend(w.styles.drain(..).map(Node::Element));
    let content = root("office:document-content").with_child(automatic).with_child(Element::new("office:body").with_child(body));

    let (sw, sh) = (pres.slide_size.cx.0, pres.slide_size.cy.0);
    let page_layout = Element::new("style:page-layout").with_attr("style:name", "PM1").with_child(
        Element::new("style:page-layout-properties")
            .with_attr("fo:margin-top", "0in")
            .with_attr("fo:margin-bottom", "0in")
            .with_attr("fo:margin-left", "0in")
            .with_attr("fo:margin-right", "0in")
            .with_attr("fo:page-width", cm(sw))
            .with_attr("fo:page-height", cm(sh))
            .with_attr("style:print-orientation", if sw >= sh { "landscape" } else { "portrait" }),
    );
    let styles = root("office:document-styles")
        .with_child(Element::new("office:styles"))
        .with_child(Element::new("office:automatic-styles").with_child(page_layout))
        .with_child(
            Element::new("office:master-styles")
                .with_child(Element::new("style:master-page").with_attr("style:name", "Default").with_attr("style:page-layout-name", "PM1")),
        );
    let meta = root("office:document-meta").with_child(Element::new("office:meta").with_child(Element::new("dc:title").with_text(pres.props.title.clone())));

    let mut manifest = Element::new("manifest:manifest")
        .with_attr("xmlns:manifest", "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0")
        .with_attr("manifest:version", "1.3");
    let mut entry = |path: &str, kind: &str| {
        manifest.children.push(Node::Element(Element::new("manifest:file-entry").with_attr("manifest:full-path", path).with_attr("manifest:media-type", kind)));
    };
    entry("/", MIME);
    entry("content.xml", "text/xml");
    entry("styles.xml", "text/xml");
    entry("meta.xml", "text/xml");
    for (name, _) in &w.pictures {
        let ext = name.rsplit('.').next().unwrap_or("png");
        let kind = crate::picture::FORMATS.iter().find(|(e, _)| *e == ext).map_or("application/octet-stream", |(_, t)| t);
        entry(name, kind);
    }

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, data: &[u8], store: bool| -> Result<(), String> {
        zip.start_file(name, if store { stored } else { deflated }).map_err(|e| e.to_string())?;
        zip.write_all(data).map_err(|e| e.to_string())
    };
    // The mimetype goes first and uncompressed, so a reader can tell the
    // kind of file from its first bytes.
    put("mimetype", MIME.as_bytes(), true)?;
    put("content.xml", &crate::xml::Document::new(content).to_bytes(), false)?;
    put("styles.xml", &crate::xml::Document::new(styles).to_bytes(), false)?;
    put("meta.xml", &crate::xml::Document::new(meta).to_bytes(), false)?;
    for (name, data) in &w.pictures {
        put(name, data, true)?;
    }
    put("META-INF/manifest.xml", &crate::xml::Document::new(manifest).to_bytes(), false)?;
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deck_survives_odp_both_ways() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let s = pres.slide_mut(0).unwrap();
        let mut tb = crate::shape::new_text_box(s.next_shape_id(), Xfrm::new(360_000, 720_000, 3_600_000, 720_000));
        tb.text_mut().unwrap().paragraphs[0].runs.push(Run::Text {
            props: RunProps { bold: Some(true), size: Some(Hpt(2800)), colour: Some(Colour::srgb(0xC00000)), ..RunProps::default() },
            text: "Quarterly review".into(),
        });
        s.tree.push(tb);
        let id = s.next_shape_id();
        s.tree.push(crate::shape::new_preset(id, "ellipse", "Oval", Xfrm::new(4_000_000, 2_000_000, 1_000_000, 1_000_000)));
        pres.set_notes(0, "Say hello").unwrap();
        let s = pres.slide_mut(0).unwrap();
        let id = s.next_shape_id();
        let mut table = crate::edit::new_table(id, 2, 3, Xfrm::new(500_000, 3_000_000, 6_000_000, 800_000));
        if let Shape::Frame(f) = &mut table {
            crate::edit::set_table_cell(f, 0, 0, "Region");
            crate::edit::set_table_cell(f, 1, 2, "42");
        }
        s.tree.push(table);

        let bytes = write(&pres).unwrap();
        assert_eq!(&bytes[30..38], b"mimetype");
        let back = read(&bytes).unwrap();
        assert_eq!(back.slides.len(), 1);
        assert_eq!(back.slide_size, pres.slide_size);
        let slide = back.slide(0).unwrap();
        let run = slide
            .tree
            .iter()
            .filter_map(Shape::text)
            .flat_map(|b| b.paragraphs.iter())
            .flat_map(|p| p.runs.iter())
            .find_map(|r| match r {
                Run::Text { props, text } if text == "Quarterly review" => Some(props.clone()),
                _ => None,
            })
            .expect("the text came back");
        assert_eq!(run.bold, Some(true));
        assert_eq!(run.size, Some(Hpt(2800)));
        assert_eq!(run.colour, Some(Colour::srgb(0xC00000)));
        let oval = slide.tree.iter().find(|s| matches!(s, Shape::Sp(sp) if preset_of(sp) == "ellipse"));
        assert_eq!(oval.and_then(Shape::xfrm).map(|x| x.off.x.0), Some(4_000_000));
        assert_eq!(slide.notes_text(), "Say hello");
        let table = slide.tree.iter().find_map(|s| match s {
            Shape::Frame(f) if f.kind == crate::shape::FrameKind::Table => Some(f),
            _ => None,
        });
        let table = table.expect("the table came back as a table");
        let cells = crate::edit::table_text(table);
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0], vec!["Region", "", ""]);
        assert_eq!(cells[1][2], "42");
        let x = table.xfrm.unwrap();
        assert!((x.ext.cx.0 - 6_000_000).abs() < 100, "{x:?}");
        assert!((x.off.y.0 - 3_000_000).abs() < 100);
    }
}
