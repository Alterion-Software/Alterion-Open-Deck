//! Owned by WP1 (text engine and Home text). Written by the scaffold.
//!
//! A text body as DrawingML has it: body properties, an optional list style,
//! and paragraphs of runs. Every element this model does not name is kept in
//! the `xml` of the nearest thing that holds it (the body's `a:bodyPr`, a
//! paragraph's `a:pPr`, a run's `a:rPr`) and written back from there.

use crate::theme::Colour;
use crate::units::{Angle, Emu, Hpt, Pct};
use crate::xml::Element;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Top,
    Middle,
    Bottom,
    Justified,
    Distributed,
}

impl Anchor {
    pub fn from_ooxml(value: &str) -> Option<Self> {
        Some(match value {
            "t" => Anchor::Top,
            "ctr" => Anchor::Middle,
            "b" => Anchor::Bottom,
            "just" => Anchor::Justified,
            "dist" => Anchor::Distributed,
            _ => return None,
        })
    }

    pub fn ooxml(self) -> &'static str {
        match self {
            Anchor::Top => "t",
            Anchor::Middle => "ctr",
            Anchor::Bottom => "b",
            Anchor::Justified => "just",
            Anchor::Distributed => "dist",
        }
    }
}

/// How text that does not fit is handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autofit {
    /// `a:noAutofit`.
    Off,
    /// `a:normAutofit`, with the scale PowerPoint worked out and stored. It
    /// is honoured as stored, never recomputed for text nobody touched.
    Shrink { font_scale: Option<Pct>, line_reduction: Option<Pct> },
    /// `a:spAutoFit`: the shape grows to fit the text.
    Resize,
}

/// `a:bodyPr`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyProps {
    /// Left, top, right and bottom insets. `None` inherits (91440 and 45720
    /// at the bottom of the chain).
    pub insets: [Option<Emu>; 4],
    pub anchor: Option<Anchor>,
    /// `wrap="square"` is `Some(true)`, `wrap="none"` `Some(false)`.
    pub wrap: Option<bool>,
    pub autofit: Option<Autofit>,
    pub rotation: Option<Angle>,
    /// `vert`, as written (`horz`, `vert`, `vert270`, `eaVert`, ...).
    pub vertical: Option<String>,
    pub xml: Option<Element>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
    Justify,
    Distributed,
}

impl Align {
    pub fn from_ooxml(value: &str) -> Option<Self> {
        Some(match value {
            "l" => Align::Left,
            "ctr" => Align::Centre,
            "r" => Align::Right,
            "just" | "justLow" => Align::Justify,
            "dist" | "thaiDist" => Align::Distributed,
            _ => return None,
        })
    }

    pub fn ooxml(self) -> &'static str {
        match self {
            Align::Left => "l",
            Align::Centre => "ctr",
            Align::Right => "r",
            Align::Justify => "just",
            Align::Distributed => "dist",
        }
    }
}

/// `a:pPr`: the level and the alignment are named, the rest (bullets,
/// spacing, indents, tabs) is in `xml` until WP1 names it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParaProps {
    /// List level, 0 to 8.
    pub level: u8,
    pub align: Option<Align>,
    pub xml: Option<Element>,
}

/// `a:rPr` (or `a:endParaRPr`, `a:defRPr`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunProps {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// `u`, as written (`sng`, `dbl`, `none`, ...).
    pub underline: Option<String>,
    /// `strike`: `sngStrike`, `dblStrike` or `noStrike`.
    pub strike: Option<String>,
    pub size: Option<Hpt>,
    pub colour: Option<Colour>,
    /// `a:latin typeface`, which may be a theme reference (`+mn-lt`).
    pub latin: Option<String>,
    pub xml: Option<Element>,
}

impl RunProps {
    /// Whether nothing is said: every property inherits.
    pub fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strike.is_none()
            && self.size.is_none()
            && self.colour.is_none()
            && self.latin.is_none()
    }

    fn rpr(&mut self) -> &mut Element {
        self.xml.get_or_insert_with(|| Element::new("a:rPr"))
    }

    /// `spc`: the space added between characters, in hundredths of a point.
    pub fn char_spacing(&self) -> Option<i32> {
        self.xml.as_ref().and_then(|e| e.attr_i64("spc")).map(|v| v as i32)
    }

    pub fn set_char_spacing(&mut self, spc: Option<i32>) {
        let e = self.rpr();
        e.put_attr("spc", spc.filter(|v| *v != 0).map(|v| v.to_string()));
    }

    /// `cap`: `all`, `small` or none.
    pub fn caps(&self) -> Option<&str> {
        self.xml.as_ref().and_then(|e| e.attr("cap")).filter(|c| *c != "none")
    }

    pub fn set_caps(&mut self, cap: Option<&str>) {
        self.rpr().put_attr("cap", Some(cap.unwrap_or("none").to_string()));
    }

    /// `a:highlight`, the colour drawn behind the characters.
    pub fn highlight(&self) -> Option<Colour> {
        self.xml.as_ref().and_then(|e| e.child("highlight")).and_then(crate::pptx::theme::colour_in)
    }

    pub fn set_highlight(&mut self, colour: Option<Colour>) {
        let e = self.rpr();
        e.remove_children(&["highlight"]);
        if let Some(c) = colour {
            let mut h = Element::new("a:highlight");
            h.children = crate::pptx::theme::solid_fill(&c).children;
            e.set_child(h, &crate::pptx::text::RPR_ORDER);
        }
    }

    /// Whether the run has an outer shadow in its `a:effectLst`.
    pub fn shadow(&self) -> bool {
        self.xml.as_ref().and_then(|e| e.child("effectLst")).is_some_and(|l| l.child("outerShdw").is_some())
    }

    pub fn set_shadow(&mut self, on: bool) {
        let e = self.rpr();
        e.remove_children(&["effectLst"]);
        if on {
            let shadow = Element::new("a:outerShdw")
                .with_attr("blurRad", "38100")
                .with_attr("dist", "38100")
                .with_attr("dir", "2700000")
                .with_attr("algn", "tl");
            let mut colour = Element::new("a:srgbClr").with_attr("val", "000000");
            colour.children.push(crate::xml::Node::Element(Element::new("a:alpha").with_attr("val", "43137")));
            let mut shadow = shadow;
            shadow.children.push(crate::xml::Node::Element(colour));
            let mut list = Element::new("a:effectLst");
            list.children.push(crate::xml::Node::Element(shadow));
            e.set_child(list, &crate::pptx::text::RPR_ORDER);
        }
    }

    /// Take every property `over` states, keeping the rest of `self`. How a
    /// level of the inheritance chain is laid over the one below it.
    pub fn overlay(&mut self, over: &RunProps) {
        if over.bold.is_some() {
            self.bold = over.bold;
        }
        if over.italic.is_some() {
            self.italic = over.italic;
        }
        if over.underline.is_some() {
            self.underline.clone_from(&over.underline);
        }
        if over.strike.is_some() {
            self.strike.clone_from(&over.strike);
        }
        if over.size.is_some() {
            self.size = over.size;
        }
        if over.colour.is_some() {
            self.colour.clone_from(&over.colour);
        }
        if over.latin.is_some() {
            self.latin.clone_from(&over.latin);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    /// `a:r`.
    Text { props: RunProps, text: String },
    /// `a:br`, a line break inside the paragraph.
    Break { props: RunProps },
    /// `a:fld`: a slide number, a date. `kind` is its `type`, `id` its GUID,
    /// `text` what was last shown for it.
    Field { kind: String, id: String, props: RunProps, text: String },
    /// Anything else in a paragraph (an equation in `mc:AlternateContent`),
    /// kept whole. It shows nothing until the package that reads it lands.
    Other { xml: Element, props: RunProps },
}

impl Run {
    pub fn props(&self) -> &RunProps {
        match self {
            Run::Text { props, .. } | Run::Break { props } | Run::Field { props, .. } | Run::Other { props, .. } => props,
        }
    }

    pub fn props_mut(&mut self) -> &mut RunProps {
        match self {
            Run::Text { props, .. } | Run::Break { props } | Run::Field { props, .. } | Run::Other { props, .. } => props,
        }
    }

    /// What the run shows. A break is a vertical tab, as PowerPoint puts one
    /// on the clipboard.
    pub fn text(&self) -> &str {
        match self {
            Run::Text { text, .. } | Run::Field { text, .. } => text,
            Run::Break { .. } => "\u{b}",
            Run::Other { .. } => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub props: ParaProps,
    pub runs: Vec<Run>,
    /// `a:endParaRPr`: how the empty end of the paragraph is set, which is
    /// the size of an empty paragraph's line.
    pub end: Option<RunProps>,
}

impl Paragraph {
    pub fn text(&self) -> String {
        self.runs.iter().map(Run::text).collect()
    }

    /// The properties of the first run, or of the paragraph's end: what a
    /// caret at the start of the paragraph types in.
    pub fn first_props(&self) -> RunProps {
        self.runs.first().map(|run| run.props().clone()).or_else(|| self.end.clone()).unwrap_or_default()
    }
}

/// `p:txBody` (or `a:txBody` in a table cell).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextBody {
    pub body: BodyProps,
    /// `a:lstStyle`, kept whole until WP1 models list levels.
    pub list_style: Option<Element>,
    pub paragraphs: Vec<Paragraph>,
    pub xml: Option<Element>,
}

impl TextBody {
    /// One empty paragraph, which is what an empty text body must hold.
    pub fn empty() -> Self {
        TextBody { paragraphs: vec![Paragraph::default()], ..TextBody::default() }
    }

    /// The text as lines, one paragraph a line.
    pub fn plain_text(&self) -> String {
        self.paragraphs.iter().map(Paragraph::text).collect::<Vec<_>>().join("\n")
    }

    pub fn is_blank(&self) -> bool {
        self.paragraphs.iter().all(|p| p.text().trim().is_empty())
    }

    /// Replace the text with `text`, a paragraph per line. Each paragraph
    /// keeps the paragraph and run properties of the paragraph that was in
    /// its place, so retyping a title does not lose its formatting; a
    /// paragraph past the old end takes the last one's.
    pub fn set_plain_text(&mut self, text: &str) {
        let old = std::mem::take(&mut self.paragraphs);
        let fallback = old.last().cloned().unwrap_or_default();
        for (index, line) in text.split('\n').enumerate() {
            let like = old.get(index).unwrap_or(&fallback);
            let props = like.first_props();
            let mut runs = Vec::new();
            // A vertical tab is a line break inside the paragraph.
            for (piece_index, piece) in line.split('\u{b}').enumerate() {
                if piece_index > 0 {
                    runs.push(Run::Break { props: props.clone() });
                }
                if !piece.is_empty() {
                    runs.push(Run::Text { props: props.clone(), text: piece.to_string() });
                }
            }
            let end = like.end.clone().or_else(|| (!props.is_empty()).then(|| props.clone()));
            self.paragraphs.push(Paragraph { props: like.props.clone(), runs, end });
        }
    }

    /// Change the run properties of every run and paragraph end, which is
    /// what a font command does to a shape selected as a whole.
    pub fn restyle(&mut self, change: &impl Fn(&mut RunProps)) {
        for paragraph in &mut self.paragraphs {
            for run in &mut paragraph.runs {
                change(run.props_mut());
            }
            let mut end = paragraph.end.take().unwrap_or_default();
            change(&mut end);
            paragraph.end = Some(end);
        }
    }

    /// Change the paragraph properties of every paragraph.
    pub fn reparagraph(&mut self, change: &impl Fn(&mut ParaProps)) {
        for paragraph in &mut self.paragraphs {
            change(&mut paragraph.props);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold_title() -> TextBody {
        let props = RunProps { bold: Some(true), size: Some(Hpt(4400)), ..RunProps::default() };
        TextBody {
            paragraphs: vec![Paragraph {
                props: ParaProps { align: Some(Align::Centre), ..ParaProps::default() },
                runs: vec![Run::Text { props, text: "Old".into() }],
                end: None,
            }],
            ..TextBody::default()
        }
    }

    #[test]
    fn retyped_text_keeps_its_formatting() {
        let mut body = bold_title();
        body.set_plain_text("New title\nSecond line");
        assert_eq!(body.plain_text(), "New title\nSecond line");
        for paragraph in &body.paragraphs {
            assert_eq!(paragraph.props.align, Some(Align::Centre));
            assert_eq!(paragraph.first_props().bold, Some(true));
            assert_eq!(paragraph.first_props().size, Some(Hpt(4400)));
        }
    }

    #[test]
    fn an_empty_line_is_an_empty_paragraph_that_remembers_its_size() {
        let mut body = bold_title();
        body.set_plain_text("a\n\nb");
        assert_eq!(body.paragraphs.len(), 3);
        assert!(body.paragraphs[1].runs.is_empty());
        assert_eq!(body.paragraphs[1].end.as_ref().and_then(|end| end.size), Some(Hpt(4400)));
    }

    #[test]
    fn a_vertical_tab_is_a_line_break() {
        let mut body = TextBody::empty();
        body.set_plain_text("one\u{b}two");
        assert_eq!(body.paragraphs[0].runs.len(), 3);
        assert!(matches!(body.paragraphs[0].runs[1], Run::Break { .. }));
        assert_eq!(body.plain_text(), "one\u{b}two");
    }

    #[test]
    fn restyling_reaches_every_run_and_the_paragraph_end() {
        let mut body = bold_title();
        body.restyle(&|props| props.italic = Some(true));
        assert_eq!(body.paragraphs[0].first_props().italic, Some(true));
        assert_eq!(body.paragraphs[0].end.as_ref().and_then(|end| end.italic), Some(true));
    }

    #[test]
    fn a_higher_level_wins_only_where_it_says_something() {
        let mut base = RunProps { bold: Some(false), size: Some(Hpt(1800)), ..RunProps::default() };
        base.overlay(&RunProps { bold: Some(true), ..RunProps::default() });
        assert_eq!(base.bold, Some(true));
        assert_eq!(base.size, Some(Hpt(1800)));
        assert!(RunProps::default().is_empty());
    }
}
