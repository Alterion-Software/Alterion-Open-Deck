//! Charts: a bar, column, line or pie chart's data, read from and written
//! to its chart part (`c:chartSpace`), and Insert > Chart.
//!
//! The values live in the part's caches, which is what PowerPoint draws
//! from too. A small workbook with the same data is embedded beside each
//! chart this writes (`c:externalData`), so PowerPoint's Edit Data opens it
//! in Excel; here the data is edited with Chart Data, which writes both.

use crate::pptx::package::{relative_target, resolve};
use crate::presentation::Presentation;
use crate::shape::{Frame, FrameKind, Shape, Xfrm};
use crate::xml::{Element, Node};

pub const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
pub const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Column,
    Bar,
    Line,
    Pie,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Column, Kind::Bar, Kind::Line, Kind::Pie];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Column => "Column",
            Kind::Bar => "Bar",
            Kind::Line => "Line",
            Kind::Pie => "Pie",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub kind: Kind,
    pub title: Option<String>,
    pub categories: Vec<String>,
    /// Each series: its name and a value per category.
    pub series: Vec<(String, Vec<f64>)>,
}

impl Chart {
    /// The chart Insert > Chart starts with.
    pub fn sample(kind: Kind) -> Self {
        Chart {
            kind,
            title: None,
            categories: ["Category 1", "Category 2", "Category 3", "Category 4"].map(String::from).to_vec(),
            series: vec![
                ("Series 1".into(), vec![4.3, 2.5, 3.5, 4.5]),
                ("Series 2".into(), vec![2.4, 4.4, 1.8, 2.8]),
                ("Series 3".into(), vec![2.0, 2.0, 3.0, 5.0]),
            ],
        }
    }

    /// The data as Chart Data shows it: a header row of series names, then
    /// a row per category, rows split by semicolons.
    pub fn to_text(&self) -> String {
        let mut rows = vec![std::iter::once("Category".to_string()).chain(self.series.iter().map(|(n, _)| n.clone())).collect::<Vec<_>>().join(", ")];
        for (i, cat) in self.categories.iter().enumerate() {
            let values = self.series.iter().map(|(_, v)| v.get(i).map_or(String::new(), |x| format!("{x}")));
            rows.push(std::iter::once(cat.clone()).chain(values).collect::<Vec<_>>().join(", "));
        }
        rows.join("; ")
    }

    /// Read data typed as [`Chart::to_text`] writes it.
    pub fn from_text(kind: Kind, text: &str) -> Option<Self> {
        let rows: Vec<Vec<String>> = text.split(['\n', ';']).map(|r| r.split(',').map(|c| c.trim().to_string()).collect()).filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty())).collect();
        let (head, body) = rows.split_first()?;
        let names: Vec<String> = head.iter().skip(1).cloned().collect();
        if names.is_empty() || body.is_empty() {
            return None;
        }
        let mut series: Vec<(String, Vec<f64>)> = names.into_iter().map(|n| (n, Vec::new())).collect();
        let mut categories = Vec::new();
        for row in body {
            categories.push(row.first().cloned().unwrap_or_default());
            for (i, s) in series.iter_mut().enumerate() {
                s.1.push(row.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0.0));
            }
        }
        Some(Chart { kind, title: None, categories, series })
    }
}

fn local(e: &Element) -> &str {
    crate::xml::local(&e.name)
}

fn descendant<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    e.elements().find_map(|c| if local(c) == name { Some(c) } else { descendant(c, name) })
}

fn cache_points(e: Option<&Element>) -> Vec<String> {
    let Some(cache) = e.and_then(|e| descendant(e, "strCache").or_else(|| descendant(e, "numCache"))) else { return Vec::new() };
    let count = cache.elements().find(|c| local(c) == "ptCount").and_then(|c| c.attr_i64("val")).unwrap_or(0) as usize;
    let mut out = vec![String::new(); count];
    for pt in cache.elements().filter(|c| local(c) == "pt") {
        let i = pt.attr_i64("idx").unwrap_or(0) as usize;
        let v = pt.elements().find(|c| local(c) == "v").map(|v| v.text()).unwrap_or_default();
        if i >= out.len() {
            out.resize(i + 1, String::new());
        }
        out[i] = v;
    }
    out
}

/// Read a chart part.
pub fn read(root: &Element) -> Option<Chart> {
    let plot = descendant(root, "plotArea")?;
    let (kind, group) = plot.elements().find_map(|g| {
        let kind = match local(g) {
            "barChart" | "bar3DChart" => {
                let dir = g.elements().find(|c| local(c) == "barDir").and_then(|d| d.attr("val"));
                if dir == Some("bar") { Kind::Bar } else { Kind::Column }
            }
            "lineChart" | "line3DChart" | "areaChart" | "scatterChart" => Kind::Line,
            "pieChart" | "pie3DChart" | "doughnutChart" => Kind::Pie,
            _ => return None,
        };
        Some((kind, g))
    })?;
    let mut categories = Vec::new();
    let mut series = Vec::new();
    for ser in group.elements().filter(|c| local(c) == "ser") {
        let name = cache_points(ser.elements().find(|c| local(c) == "tx")).into_iter().next().unwrap_or_else(|| format!("Series {}", series.len() + 1));
        let cats = cache_points(ser.elements().find(|c| local(c) == "cat" || local(c) == "xVal"));
        if categories.is_empty() {
            categories = cats;
        }
        let values = cache_points(ser.elements().find(|c| local(c) == "val" || local(c) == "yVal")).iter().map(|v| v.parse().unwrap_or(0.0)).collect();
        series.push((name, values));
    }
    let title = descendant(root, "title").map(|t| {
        let mut s = String::new();
        fn texts(e: &Element, out: &mut String) {
            for c in e.elements() {
                if crate::xml::local(&c.name) == "t" {
                    out.push_str(&c.text());
                } else {
                    texts(c, out);
                }
            }
        }
        texts(t, &mut s);
        s
    }).filter(|s| !s.is_empty());
    if categories.is_empty() {
        let n = series.iter().map(|(_, v): &(String, Vec<f64>)| v.len()).max().unwrap_or(0);
        categories = (1..=n).map(|i| i.to_string()).collect();
    }
    Some(Chart { kind, title, categories, series })
}

fn el(name: &str) -> Element {
    Element::new(name)
}

fn val(name: &str, v: impl Into<String>) -> Element {
    Element::new(name).with_attr("val", v)
}

fn cache(kind: &str, points: &[String]) -> Element {
    let mut c = el(kind);
    if kind == "c:numCache" {
        c.children.push(Node::Element(el("c:formatCode").with_text("General")));
    }
    c.children.push(Node::Element(val("c:ptCount", points.len().to_string())));
    for (i, p) in points.iter().enumerate() {
        c.children.push(Node::Element(val("c:pt", "").with_attr("idx", i.to_string()).with_child(el("c:v").with_text(p.clone()))));
    }
    for e in c.elements_mut() {
        if e.name == "c:pt" {
            e.remove_attr("val");
        }
    }
    c
}

/// Column letter of a 0-based index, for the references the caches name.
fn column(i: usize) -> String {
    let mut n = i + 1;
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

/// The relationship from a chart part to its embedded workbook.
pub const WORKBOOK_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
pub const WORKBOOK_CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The chart's data as a minimal .xlsx: one sheet, `Sheet1`, with the
/// categories down column A from row 2 and each series in a column from B,
/// its name in row 1, where the chart part's references point.
pub fn workbook(chart: &Chart) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let cell_text = |r: usize, c: usize, text: &str| format!(r#"<c r="{}{}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, column(c), r, escape(text));
    let mut rows = String::new();
    let mut header = cell_text(1, 0, " ");
    for (i, (name, _)) in chart.series.iter().enumerate() {
        header.push_str(&cell_text(1, i + 1, name));
    }
    rows.push_str(&format!(r#"<row r="1">{header}</row>"#));
    for (n, category) in chart.categories.iter().enumerate() {
        let r = n + 2;
        let mut row = cell_text(r, 0, category);
        for (i, (_, values)) in chart.series.iter().enumerate() {
            if let Some(v) = values.get(n) {
                row.push_str(&format!(r#"<c r="{}{}"><v>{}</v></c>"#, column(i + 1), r, v));
            }
        }
        rows.push_str(&format!(r#"<row r="{r}">{row}</row>"#));
    }
    let decl = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let files: [(&str, String); 6] = [
        (
            "[Content_Types].xml",
            format!(
                r#"{decl}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(r#"{decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ),
        (
            "xl/workbook.xml",
            format!(r#"{decl}<workbook xmlns="{main}" xmlns:r="{rel}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(r#"{decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{rel}/styles" Target="styles.xml"/></Relationships>"#),
        ),
        (
            "xl/styles.xml",
            format!(r#"{decl}<styleSheet xmlns="{main}"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#),
        ),
        ("xl/worksheets/sheet1.xml", format!(r#"{decl}<worksheet xmlns="{main}"><sheetData>{rows}</sheetData></worksheet>"#)),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// Write `chart` into `part` with its workbook beside it: the workbook the
/// part already links to is replaced, else a new one is made and linked.
fn put_chart(pres: &mut Presentation, part: &str, chart: &Chart) {
    use crate::pptx::package::rels_name;
    let mut rels = pres.package.rels_of(part).unwrap_or_default();
    let linked = rels.items.iter().find(|r| r.kind == WORKBOOK_REL && !r.external).map(|r| (r.id.clone(), resolve(part, &r.target)));
    let (rid, book) = match linked {
        Some(found) => found,
        None => {
            let book = pres.free_part("ppt/embeddings/Microsoft_Excel_Worksheet{}.xlsx");
            let rid = rels.add(WORKBOOK_REL, relative_target(part, &book));
            pres.package.put(&rels_name(part), rels.to_bytes());
            (rid, book)
        }
    };
    let mut root = write(chart);
    match workbook(chart) {
        Ok(bytes) => {
            pres.package.put(&book, bytes);
            root.children.push(Node::Element(el("c:externalData").with_attr("r:id", rid).with_child(val("c:autoUpdate", "0"))));
        }
        Err(_) => pres.package.remove(&book),
    }
    pres.package.put(part, crate::xml::Document::new(root).to_bytes());
}

/// A chart part for `chart`.
pub fn write(chart: &Chart) -> Element {
    let rows = chart.categories.len();
    let mut group = match chart.kind {
        Kind::Column | Kind::Bar => el("c:barChart")
            .with_child(val("c:barDir", if chart.kind == Kind::Bar { "bar" } else { "col" }))
            .with_child(val("c:grouping", "clustered"))
            .with_child(val("c:varyColors", "0")),
        Kind::Line => el("c:lineChart").with_child(val("c:grouping", "standard")).with_child(val("c:varyColors", "0")),
        Kind::Pie => el("c:pieChart").with_child(val("c:varyColors", "1")),
    };
    for (i, (name, values)) in chart.series.iter().enumerate() {
        let col = column(i + 1);
        let mut ser = el("c:ser").with_child(val("c:idx", i.to_string())).with_child(val("c:order", i.to_string()));
        ser.children.push(Node::Element(el("c:tx").with_child(el("c:strRef").with_child(el("c:f").with_text(format!("Sheet1!${col}$1"))).with_child(cache("c:strCache", std::slice::from_ref(name))))));
        if chart.kind == Kind::Line {
            ser.children.push(Node::Element(el("c:marker").with_child(val("c:symbol", "none"))));
        }
        ser.children.push(Node::Element(el("c:cat").with_child(
            el("c:strRef").with_child(el("c:f").with_text(format!("Sheet1!$A$2:$A${}", rows + 1))).with_child(cache("c:strCache", &chart.categories)),
        )));
        let nums: Vec<String> = values.iter().map(|v| format!("{v}")).collect();
        ser.children.push(Node::Element(el("c:val").with_child(
            el("c:numRef").with_child(el("c:f").with_text(format!("Sheet1!${col}$2:${col}${}", rows + 1))).with_child(cache("c:numCache", &nums)),
        )));
        if chart.kind == Kind::Line {
            ser.children.push(Node::Element(val("c:smooth", "0")));
        }
        group.children.push(Node::Element(ser));
    }
    let mut plot = el("c:plotArea").with_child(el("c:layout"));
    if chart.kind == Kind::Pie {
        group.children.push(Node::Element(val("c:firstSliceAng", "0")));
        plot.children.push(Node::Element(group));
    } else {
        if chart.kind != Kind::Line {
            group.children.push(Node::Element(val("c:gapWidth", "219")));
        }
        group.children.push(Node::Element(val("c:axId", "111111111")));
        group.children.push(Node::Element(val("c:axId", "222222222")));
        plot.children.push(Node::Element(group));
        let (cat_pos, val_pos) = if chart.kind == Kind::Bar { ("l", "b") } else { ("b", "l") };
        plot.children.push(Node::Element(
            el("c:catAx")
                .with_child(val("c:axId", "111111111"))
                .with_child(el("c:scaling").with_child(val("c:orientation", "minMax")))
                .with_child(val("c:delete", "0"))
                .with_child(val("c:axPos", cat_pos))
                .with_child(val("c:crossAx", "222222222")),
        ));
        plot.children.push(Node::Element(
            el("c:valAx")
                .with_child(val("c:axId", "222222222"))
                .with_child(el("c:scaling").with_child(val("c:orientation", "minMax")))
                .with_child(val("c:delete", "0"))
                .with_child(val("c:axPos", val_pos))
                .with_child(el("c:majorGridlines"))
                .with_child(val("c:crossAx", "111111111")),
        ));
    }
    let mut c = el("c:chart");
    if let Some(title) = &chart.title {
        c.children.push(Node::Element(el("c:title").with_child(
            el("c:tx").with_child(el("c:rich").with_child(el("a:bodyPr")).with_child(el("a:p").with_child(el("a:r").with_child(el("a:t").with_text(title.clone()))))),
        ).with_child(val("c:overlay", "0"))));
    }
    c.children.push(Node::Element(val("c:autoTitleDeleted", if chart.title.is_some() { "0" } else { "1" })));
    c.children.push(Node::Element(plot));
    c.children.push(Node::Element(el("c:legend").with_child(val("c:legendPos", "b")).with_child(val("c:overlay", "0"))));
    c.children.push(Node::Element(val("c:plotVisOnly", "1")));
    el("c:chartSpace")
        .with_attr("xmlns:c", NS_C)
        .with_attr("xmlns:a", NS_A)
        .with_attr("xmlns:r", NS_R)
        .with_child(val("c:roundedCorners", "0"))
        .with_child(c)
}

/// The chart part a frame shows, from slide `index`.
pub fn part_of(pres: &Presentation, index: usize, frame: &Frame) -> Option<String> {
    let id = descendant(&frame.xml, "chart")?.attr("r:id")?;
    let slide = pres.slide(index)?;
    let rel = slide.rels.get(id)?;
    Some(resolve(&slide.part, &rel.target))
}

/// The chart a frame on slide `index` shows.
pub fn of(pres: &Presentation, index: usize, frame: &Frame) -> Option<Chart> {
    read(&pres.package.xml(&part_of(pres, index, frame)?).ok()?.root)
}

/// Replace the data of the chart a frame shows.
pub fn set(pres: &mut Presentation, index: usize, frame: &Frame, chart: &Chart) {
    if let Some(part) = part_of(pres, index, frame) {
        // Keep the old title when the new data does not name one.
        let mut chart = chart.clone();
        if chart.title.is_none() {
            chart.title = of(pres, index, frame).and_then(|c| c.title);
        }
        put_chart(pres, &part, &chart);
    }
}

/// Insert > Chart: a new chart part and the frame that shows it. Gives the
/// new shape's id.
pub fn insert(pres: &mut Presentation, index: usize, chart: &Chart, xfrm: Xfrm) -> Option<u32> {
    let part = pres.free_part("ppt/charts/chart{}.xml");
    put_chart(pres, &part, chart);
    let slide = pres.slide_mut(index)?;
    let rel = slide.rels.add(REL, relative_target(&slide.part, &part));
    let id = slide.next_shape_id();
    let xml = format!(
        r#"<p:graphicFrame xmlns:a="{NS_A}" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="{NS_R}"><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Chart {}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="{NS_C}"><c:chart xmlns:c="{NS_C}" r:id="{rel}"/></a:graphicData></a:graphic></p:graphicFrame>"#,
        id.saturating_sub(1).max(1),
        xfrm.off.x.0,
        xfrm.off.y.0,
        xfrm.ext.cx.0,
        xfrm.ext.cy.0
    );
    let mut e = crate::xml::parse(xml.as_bytes()).ok()?.root;
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    let mut shape = crate::pptx::shape::read_shape(&e);
    if let Shape::Frame(f) = &mut shape {
        f.kind = FrameKind::Chart;
    }
    slide.tree.push(shape);
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_is_inserted_read_edited_and_saved() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let id = insert(&mut pres, 0, &Chart::sample(Kind::Column), Xfrm::new(0, 0, 4_000_000, 3_000_000)).unwrap();
        let frame = match pres.slide(0).unwrap().shape(id) {
            Some(Shape::Frame(f)) => f.clone(),
            _ => panic!("a frame"),
        };
        assert_eq!(of(&pres, 0, &frame), Some(Chart::sample(Kind::Column)));
        let edited = Chart::from_text(Kind::Pie, "Category, Votes; Yes, 12; No, 5").unwrap();
        set(&mut pres, 0, &frame, &edited);
        let back = crate::pptx::read(&crate::pptx::write(&pres, crate::potx::DeckKind::Presentation).unwrap()).unwrap();
        let frame = match back.slide(0).unwrap().shape(id) {
            Some(Shape::Frame(f)) => f.clone(),
            _ => panic!("a frame after saving"),
        };
        assert_eq!(frame.kind, FrameKind::Chart);
        let chart = of(&back, 0, &frame).unwrap();
        assert_eq!(chart.kind, Kind::Pie);
        assert_eq!(chart.categories, vec!["Yes".to_string(), "No".to_string()]);
        assert_eq!(chart.series, vec![("Votes".to_string(), vec![12.0, 5.0])]);

        // One workbook, linked from the chart, holding the edited data.
        let part = part_of(&back, 0, &frame).unwrap();
        let rels = back.package.rels_of(&part).unwrap();
        let link = rels.items.iter().find(|r| r.kind == WORKBOOK_REL).expect("the chart links its workbook");
        let book = resolve(&part, &link.target);
        let books = back.package.parts.iter().filter(|p| p.name.ends_with(".xlsx")).count();
        assert_eq!(books, 1);
        let root = back.package.xml(&part).unwrap().root;
        assert_eq!(root.child("externalData").and_then(|e| e.attr("r:id")), Some(link.id.as_str()));
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(back.package.get(&book).unwrap().to_vec())).unwrap();
        let mut sheet = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut sheet).unwrap();
        assert!(sheet.contains(r#"<c r="A2" t="inlineStr"><is><t xml:space="preserve">Yes</t>"#), "{sheet}");
        assert!(sheet.contains(r#"<c r="B3"><v>5</v></c>"#), "{sheet}");
        assert!(sheet.contains(">Votes<"));
        let types = String::from_utf8(back.package.get("[Content_Types].xml").unwrap().to_vec()).unwrap();
        assert!(types.contains(r#"Extension="xlsx""#), "{types}");
        assert_eq!(Chart::from_text(Kind::Bar, &Chart::sample(Kind::Bar).to_text()), Some(Chart::sample(Kind::Bar)));
    }
}
