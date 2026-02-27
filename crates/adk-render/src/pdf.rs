//! Presentations as PDF: full page slides, notes pages and handouts, for
//! export and for printing.
//!
//! Each slide is drawn by the one renderer (`svg.rs`, then `raster.rs`) and
//! placed on its page as a picture, so the PDF is exactly what the canvas
//! shows. Words around the slides (notes, headers, the handout lines) are set
//! in Helvetica, one of the faces every PDF reader carries, so no font file
//! is embedded.

use std::io::Write as _;

use adk_core::presentation::Presentation;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};

use crate::svg::{self, Options};

/// What each page holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// One slide filling the page, the page the slide's own shape.
    #[default]
    Slides,
    /// A slide over its speaker notes, on paper.
    Notes,
    /// Several slides to a page, on paper.
    Handouts(u8),
    /// Each slide's title and text as an outline, on paper.
    Outline,
}

impl Layout {
    pub const ALL: [Layout; 9] = [
        Layout::Slides,
        Layout::Notes,
        Layout::Outline,
        Layout::Handouts(1),
        Layout::Handouts(2),
        Layout::Handouts(3),
        Layout::Handouts(4),
        Layout::Handouts(6),
        Layout::Handouts(9),
    ];

    pub fn label(self) -> String {
        match self {
            Layout::Slides => "Full Page Slides".into(),
            Layout::Notes => "Notes Pages".into(),
            Layout::Outline => "Outline".into(),
            Layout::Handouts(1) => "Handouts: 1 slide per page".into(),
            Layout::Handouts(n) => format!("Handouts: {n} slides per page"),
        }
    }

    pub fn key(self) -> String {
        match self {
            Layout::Slides => "slides".into(),
            Layout::Notes => "notes".into(),
            Layout::Outline => "outline".into(),
            Layout::Handouts(n) => format!("handouts{n}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Layout::ALL.into_iter().find(|l| l.key() == key)
    }
}

/// How a print or export is made.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    pub layout: Layout,
    /// Slide indices to include, in order.
    pub slides: Vec<usize>,
    /// Paper in points for notes, handouts and outlines (A4 or Letter).
    pub paper: (f32, f32),
    /// Draw a thin frame around each slide.
    pub frame: bool,
    /// Grayscale output.
    pub grayscale: bool,
    /// Pixels per point the slides are drawn at.
    pub quality: f32,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { layout: Layout::Slides, slides: Vec::new(), paper: A4, frame: false, grayscale: false, quality: 2.0 }
    }
}

pub const A4: (f32, f32) = (595.28, 841.89);
pub const LETTER: (f32, f32) = (612.0, 792.0);

/// Which slides a range like `1-3, 5` names, as indices, in the order given.
/// `None` when the text is not a range or names no slide in `1..=count`.
pub fn parse_range(text: &str, count: usize) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    for part in text.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
            None => {
                let n = part.parse::<usize>().ok()?;
                (n, n)
            }
        };
        if a == 0 || b == 0 || a > b {
            return None;
        }
        for n in a..=b.min(count) {
            out.push(n - 1);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// One picture placed on a page.
struct Placed {
    rect: (f32, f32, f32, f32),
    image: Ref,
}

/// Bytes a string is set in: WinAnsi, with anything outside it as `?`.
fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\u{20}'..='\u{7e}' => c as u8,
            '\u{a0}'..='\u{ff}' => c as u32 as u8,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201c}' => 0x93,
            '\u{201d}' => 0x94,
            '\u{2022}' => 0x95,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{20ac}' => 0x80,
            _ => b'?',
        })
        .collect()
}

/// Helvetica's width of a string, in points at `size`.
fn width(text: &str, size: f32) -> f32 {
    let m = crate::fonts::metrics(&crate::fonts::family("Liberation Sans"), false, false);
    m.width(text, f64::from(size)) as f32
}

/// Break text into lines no wider than `max` at `size`.
fn wrap(text: &str, size: f32, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if width(&test, size) > max && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = test;
            }
        }
        lines.push(line);
    }
    lines
}

struct Doc {
    pdf: Pdf,
    next: i32,
    pages: Vec<Ref>,
    font: Ref,
    bold: Ref,
    page_tree: Ref,
}

impl Doc {
    fn new() -> Self {
        let mut doc = Doc { pdf: Pdf::new(), next: 1, pages: Vec::new(), font: Ref::new(1), bold: Ref::new(1), page_tree: Ref::new(1) };
        doc.page_tree = doc.alloc();
        doc.font = doc.alloc();
        doc.bold = doc.alloc();
        doc.pdf.type1_font(doc.font).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
        doc.pdf.type1_font(doc.bold).base_font(Name(b"Helvetica-Bold")).encoding_predefined(Name(b"WinAnsiEncoding"));
        doc
    }

    fn alloc(&mut self) -> Ref {
        let r = Ref::new(self.next);
        self.next += 1;
        r
    }

    /// Draw a slide and add it as an image object.
    fn slide_image(&mut self, pres: &Presentation, index: usize, px_w: f32, grayscale: bool) -> Option<(Ref, u32, u32)> {
        let (svg, _) = svg::slide(pres, index, &Options { width: Some(f64::from(px_w)), ..Options::default() })?;
        let picture = crate::raster::draw(&svg).ok()?;
        let mut rgb = picture.rgb();
        if grayscale {
            for px in rgb.chunks_mut(3) {
                let y = (0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])) as u8;
                px.copy_from_slice(&[y, y, y]);
            }
        }
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&rgb).ok()?;
        let data = enc.finish().ok()?;
        let id = self.alloc();
        let mut image = self.pdf.image_xobject(id, &data);
        image.filter(Filter::FlateDecode);
        image.width(picture.width as i32);
        image.height(picture.height as i32);
        image.color_space().device_rgb();
        image.bits_per_component(8);
        image.finish();
        Some((id, picture.width, picture.height))
    }

    fn page(&mut self, size: (f32, f32), images: &[Placed], content: Content) {
        let page_id = self.alloc();
        let content_id = self.alloc();
        let mut c = Content::new();
        for (i, p) in images.iter().enumerate() {
            let _ = i;
            c.save_state();
            c.transform([p.rect.2, 0.0, 0.0, p.rect.3, p.rect.0, size.1 - p.rect.1 - p.rect.3]);
            c.x_object(Name(format!("Im{}", p.image.get()).as_bytes()));
            c.restore_state();
        }
        let mut bytes = c.finish().into_vec();
        bytes.extend_from_slice(&content.finish().into_vec());
        self.pdf.stream(content_id, &bytes);
        let mut page = self.pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, size.0, size.1));
        page.parent(self.page_tree);
        page.contents(content_id);
        let mut resources = page.resources();
        {
            let mut objects = resources.x_objects();
            for p in images {
                objects.pair(Name(format!("Im{}", p.image.get()).as_bytes()), p.image);
            }
        }
        resources.fonts().pair(Name(b"F1"), self.font).pair(Name(b"F2"), self.bold);
        resources.finish();
        page.finish();
        self.pages.push(page_id);
    }

    fn finish(mut self, title: &str) -> Vec<u8> {
        let catalog = self.alloc();
        let info = self.alloc();
        let count = self.pages.len() as i32;
        self.pdf.pages(self.page_tree).kids(self.pages.iter().copied()).count(count);
        self.pdf.catalog(catalog).pages(self.page_tree);
        self.pdf.document_info(info).title(pdf_writer::TextStr(title)).producer(pdf_writer::TextStr("Alterion Open Deck"));
        self.pdf.finish()
    }
}

fn text(c: &mut Content, font: &[u8], size: f32, x: f32, y: f32, value: &str) {
    c.begin_text();
    c.set_font(Name(font), size);
    c.set_fill_gray(0.1);
    c.next_line(x, y);
    c.show(Str(&encode(value)));
    c.end_text();
}

fn frame_rect(c: &mut Content, page_h: f32, r: (f32, f32, f32, f32)) {
    c.set_stroke_gray(0.55);
    c.set_line_width(0.5);
    c.rect(r.0, page_h - r.1 - r.3, r.2, r.3);
    c.stroke();
}

/// Make the PDF.
pub fn write(pres: &Presentation, setup: &Setup) -> Vec<u8> {
    let mut doc = Doc::new();
    let slide_w = pres.slide_size.cx.0 as f32 / 12_700.0;
    let slide_h = pres.slide_size.cy.0 as f32 / 12_700.0;
    let indices: Vec<usize> = if setup.slides.is_empty() { (0..pres.slides.len()).collect() } else { setup.slides.clone() };
    let px = |w_pt: f32| (w_pt * setup.quality).clamp(64.0, 4096.0);
    match setup.layout {
        Layout::Slides => {
            for &i in &indices {
                let Some((image, _, _)) = doc.slide_image(pres, i, px(slide_w), setup.grayscale) else { continue };
                let mut c = Content::new();
                if setup.frame {
                    frame_rect(&mut c, slide_h, (0.5, 0.5, slide_w - 1.0, slide_h - 1.0));
                }
                doc.page((slide_w, slide_h), &[Placed { rect: (0.0, 0.0, slide_w, slide_h), image }], c);
            }
        }
        Layout::Notes => {
            let (pw, ph) = setup.paper;
            let margin = 54.0;
            for &i in &indices {
                let Some((image, _, _)) = doc.slide_image(pres, i, px(pw), setup.grayscale) else { continue };
                let w = pw - 2.0 * margin;
                let h = w * slide_h / slide_w;
                let rect = (margin, margin, w, h);
                let mut c = Content::new();
                frame_rect(&mut c, ph, rect);
                let notes = pres.slide(i).map(|s| s.notes_text()).unwrap_or_default();
                let mut y = ph - margin - h - 30.0;
                for line in wrap(&notes, 12.0, w) {
                    if y < margin {
                        break;
                    }
                    text(&mut c, b"F1", 12.0, margin, y, &line);
                    y -= 15.0;
                }
                text(&mut c, b"F1", 9.0, pw - margin - 20.0, 30.0, &(i + 1).to_string());
                doc.page((pw, ph), &[Placed { rect, image }], c);
            }
        }
        Layout::Outline => {
            let (pw, ph) = setup.paper;
            let margin = 54.0;
            let mut c = Content::new();
            let mut y = ph - margin;
            let mut pages: Vec<Content> = Vec::new();
            for &i in &indices {
                let Some(slide) = pres.slide(i) else { continue };
                let title = slide.title().unwrap_or_default();
                if y < margin + 40.0 {
                    pages.push(std::mem::replace(&mut c, Content::new()));
                    y = ph - margin;
                }
                text(&mut c, b"F2", 13.0, margin, y, &format!("{}  {}", i + 1, title));
                y -= 18.0;
                for shape in &slide.tree {
                    if shape.placeholder().is_some_and(|p| p.is_title()) {
                        continue;
                    }
                    let Some(body) = shape.text() else { continue };
                    for p in &body.paragraphs {
                        let t = p.text();
                        if t.trim().is_empty() {
                            continue;
                        }
                        let indent = margin + 18.0 + f32::from(p.props.level) * 18.0;
                        for line in wrap(&t, 11.0, pw - indent - margin) {
                            if y < margin {
                                pages.push(std::mem::replace(&mut c, Content::new()));
                                y = ph - margin;
                            }
                            text(&mut c, b"F1", 11.0, indent, y, &line);
                            y -= 14.0;
                        }
                    }
                }
                y -= 10.0;
            }
            pages.push(c);
            for page in pages {
                doc.page((pw, ph), &[], page);
            }
        }
        Layout::Handouts(n) => {
            let (pw, ph) = setup.paper;
            let n = n.max(1) as usize;
            let (cols, rows) = match n {
                1 => (1, 1),
                2 => (1, 2),
                3 => (1, 3),
                4 => (2, 2),
                6 => (2, 3),
                _ => (3, 3),
            };
            let margin = 40.0;
            let gap = 18.0;
            // Three to a page leaves room for lines to write on beside each.
            let lined = n == 3;
            let cell_w = (pw - 2.0 * margin - gap * (cols as f32 - 1.0)) / cols as f32;
            let cell_h = (ph - 2.0 * margin - gap * (rows as f32 - 1.0)) / rows as f32;
            let slot_w = if lined { cell_w * 0.5 } else { cell_w };
            for chunk in indices.chunks(n) {
                let mut images = Vec::new();
                let mut c = Content::new();
                for (k, &i) in chunk.iter().enumerate() {
                    let (col, row) = (k % cols, k / cols);
                    let (mut w, mut h) = (slot_w, slot_w * slide_h / slide_w);
                    if h > cell_h {
                        h = cell_h;
                        w = h * slide_w / slide_h;
                    }
                    let x = margin + col as f32 * (cell_w + gap);
                    let y = margin + row as f32 * (cell_h + gap) + (cell_h - h) / 2.0;
                    let Some((image, _, _)) = doc.slide_image(pres, i, px(w), setup.grayscale) else { continue };
                    frame_rect(&mut c, ph, (x, y, w, h));
                    if lined {
                        c.set_stroke_gray(0.7);
                        c.set_line_width(0.5);
                        let lx = x + w + 18.0;
                        let mut ly = y + 14.0;
                        while ly < y + h {
                            c.move_to(lx, ph - ly);
                            c.line_to(x + cell_w, ph - ly);
                            ly += 18.0;
                        }
                        c.stroke();
                    }
                    images.push(Placed { rect: (x, y, w, h), image });
                }
                doc.page((pw, ph), &images, c);
            }
        }
    }
    if doc.pages.is_empty() {
        doc.page(setup.paper, &[], Content::new());
    }
    doc.finish(&pres.props.title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_read_as_people_type_them() {
        assert_eq!(parse_range("1-3, 5", 10), Some(vec![0, 1, 2, 4]));
        assert_eq!(parse_range("2", 3), Some(vec![1]));
        assert_eq!(parse_range("4-9", 5), Some(vec![3, 4]));
        assert_eq!(parse_range("0", 5), None);
        assert_eq!(parse_range("x", 5), None);
        assert_eq!(parse_range("", 5), None);
    }

    #[test]
    fn every_layout_makes_a_pdf() {
        let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let layout = pres.layouts()[1].0;
        pres.add_slide(layout, Some(0)).unwrap();
        pres.set_notes(0, "Speak slowly.").unwrap();
        for layout in Layout::ALL {
            let pdf = write(&pres, &Setup { layout, quality: 0.5, ..Setup::default() });
            assert!(pdf.starts_with(b"%PDF"), "{layout:?}");
            assert!(pdf.len() > 200);
        }
    }

    #[test]
    fn layouts_have_stable_keys() {
        for l in Layout::ALL {
            assert_eq!(Layout::from_key(&l.key()), Some(l));
        }
    }
}
