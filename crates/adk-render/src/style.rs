//! Text styles worked out down the inheritance chain.
//!
//! A run on a slide takes its looks from, bottom to top: the presentation's
//! default text style, the master's title, body or other style, the master
//! placeholder's list style, the layout placeholder's list style, the shape's
//! own list style, the paragraph's properties and finally the run's. Each
//! level states some properties and leaves the rest to the level beneath, so
//! the chain is folded from the bottom up into one complete style.

use adk_core::text::{Align, Paragraph, RunProps};
use adk_core::theme::Colour;
use adk_core::xml::{Element, local};

/// How a line or a gap is measured: a share of the line, or points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spacing {
    /// Thousandths of a percent of single spacing (100000 is single).
    Percent(i32),
    /// Hundredths of a point.
    Points(i32),
}

/// What a paragraph's bullet is.
#[derive(Debug, Clone, PartialEq)]
pub enum Bullet {
    None,
    Char { ch: String, font: Option<String> },
    /// `a:buAutoNum type`, and the number it starts at.
    Number { scheme: String, start: u32 },
}

/// A run's looks, every property decided.
#[derive(Debug, Clone, PartialEq)]
pub struct RunStyle {
    /// Hundredths of a point.
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// `None` until a level names one; the renderer then uses `tx1`.
    pub colour: Option<Colour>,
    /// The typeface, possibly a theme reference (`+mn-lt`).
    pub latin: String,
    /// Superscript (positive) or subscript (negative), thousandths of a
    /// percent of the size.
    pub baseline: i32,
    /// Extra space between characters, hundredths of a point.
    pub spacing: i32,
    /// `cap="all"` or `cap="small"`.
    pub caps: bool,
    /// A hyperlink on the run, by relationship id.
    pub link: Option<String>,
    pub highlight: Option<Colour>,
    /// An outer shadow in the run's `a:effectLst`.
    pub shadow: bool,
}

impl Default for RunStyle {
    fn default() -> Self {
        RunStyle {
            size: 1800,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            colour: None,
            latin: "+mn-lt".into(),
            baseline: 0,
            spacing: 0,
            caps: false,
            link: None,
            highlight: None,
            shadow: false,
        }
    }
}

/// A paragraph's looks, every property decided.
#[derive(Debug, Clone, PartialEq)]
pub struct ParaStyle {
    pub align: Align,
    /// Left margin and first line indent, EMU.
    pub margin: i64,
    pub indent: i64,
    pub line: Spacing,
    pub before: Spacing,
    pub after: Spacing,
    pub bullet: Bullet,
    pub bullet_colour: Option<Colour>,
    /// Bullet size as thousandths of a percent of the text.
    pub bullet_size: i32,
    pub run: RunStyle,
}

impl Default for ParaStyle {
    fn default() -> Self {
        ParaStyle {
            align: Align::Left,
            margin: 0,
            indent: 0,
            line: Spacing::Percent(100_000),
            before: Spacing::Points(0),
            after: Spacing::Points(0),
            bullet: Bullet::None,
            bullet_colour: None,
            bullet_size: 100_000,
            run: RunStyle::default(),
        }
    }
}

fn spacing(e: Option<&Element>) -> Option<Spacing> {
    let e = e?;
    if let Some(pct) = e.child("spcPct").and_then(|p| p.attr_i64("val")) {
        return Some(Spacing::Percent(pct as i32));
    }
    e.child("spcPts").and_then(|p| p.attr_i64("val")).map(|v| Spacing::Points(v as i32))
}

/// Lay run properties (`a:defRPr`, `a:rPr`) over a run style.
pub fn overlay_run(style: &mut RunStyle, e: &Element) {
    if let Some(sz) = e.attr_i64("sz") {
        style.size = sz as i32;
    }
    if let Some(b) = e.attr_bool("b") {
        style.bold = b;
    }
    if let Some(i) = e.attr_bool("i") {
        style.italic = i;
    }
    if let Some(u) = e.attr("u") {
        style.underline = u != "none";
    }
    if let Some(s) = e.attr("strike") {
        style.strike = s != "noStrike";
    }
    if let Some(b) = e.attr_i64("baseline") {
        style.baseline = b as i32;
    }
    if let Some(s) = e.attr_i64("spc") {
        style.spacing = s as i32;
    }
    if let Some(cap) = e.attr("cap") {
        style.caps = cap != "none";
    }
    if let Some(fill) = e.child("solidFill").and_then(adk_core::pptx::theme::colour_in) {
        style.colour = Some(fill);
    }
    if let Some(face) = e.child("latin").and_then(|l| l.attr("typeface")) {
        style.latin = face.to_string();
    }
    if let Some(link) = e.child("hlinkClick").and_then(|l| l.attr("r:id")) {
        style.link = Some(link.to_string());
    }
    if let Some(hl) = e.child("highlight").and_then(adk_core::pptx::theme::colour_in) {
        style.highlight = Some(hl);
    }
    if let Some(list) = e.child("effectLst") {
        style.shadow = list.child("outerShdw").is_some();
    }
}

/// Lay the run properties the model names over a run style. The kept
/// element is read first for what the model does not name (baseline,
/// spacing, links), then the model's own fields win.
pub fn overlay_run_props(style: &mut RunStyle, props: &RunProps) {
    if let Some(xml) = &props.xml {
        overlay_run(style, xml);
    }
    if let Some(b) = props.bold {
        style.bold = b;
    }
    if let Some(i) = props.italic {
        style.italic = i;
    }
    if let Some(u) = &props.underline {
        style.underline = u != "none";
    }
    if let Some(s) = &props.strike {
        style.strike = s != "noStrike";
    }
    if let Some(size) = props.size {
        style.size = size.0;
    }
    if let Some(colour) = &props.colour {
        style.colour = Some(colour.clone());
    }
    if let Some(latin) = &props.latin {
        style.latin.clone_from(latin);
    }
}

/// Lay paragraph properties (`a:lvlNpPr`, `a:pPr`) over a paragraph style.
pub fn overlay_para(style: &mut ParaStyle, e: &Element) {
    if let Some(m) = e.attr_i64("marL") {
        style.margin = m;
    }
    if let Some(i) = e.attr_i64("indent") {
        style.indent = i;
    }
    if let Some(a) = e.attr("algn").and_then(Align::from_ooxml) {
        style.align = a;
    }
    if let Some(s) = spacing(e.child("lnSpc")) {
        style.line = s;
    }
    if let Some(s) = spacing(e.child("spcBef")) {
        style.before = s;
    }
    if let Some(s) = spacing(e.child("spcAft")) {
        style.after = s;
    }
    for child in e.elements() {
        match local(&child.name) {
            "buNone" => style.bullet = Bullet::None,
            "buChar" => {
                let font = match &style.bullet {
                    Bullet::Char { font, .. } => font.clone(),
                    _ => None,
                };
                style.bullet = Bullet::Char { ch: child.attr("char").unwrap_or("\u{2022}").to_string(), font };
            }
            "buAutoNum" => {
                style.bullet = Bullet::Number {
                    scheme: child.attr("type").unwrap_or("arabicPeriod").to_string(),
                    start: child.attr_i64("startAt").map_or(1, |s| s.max(1) as u32),
                }
            }
            "buFont" => {
                if let Bullet::Char { font, .. } = &mut style.bullet {
                    *font = child.attr("typeface").map(String::from);
                }
            }
            "buClr" => style.bullet_colour = adk_core::pptx::theme::colour_in(child),
            "buClrTx" => style.bullet_colour = None,
            "buSzPct" => style.bullet_size = child.attr_i64("val").map_or(100_000, |v| v as i32),
            "defRPr" => overlay_run(&mut style.run, child),
            _ => {}
        }
    }
    // A bullet font named before the bullet itself is kept for it.
    if let (Bullet::Char { font, .. }, Some(bu)) = (&mut style.bullet, e.child("buFont")) {
        *font = bu.attr("typeface").map(String::from);
    }
}

/// The level element of a list style (`a:lvl1pPr` for level 0), if stated.
pub fn level_of(list: &Element, level: u8) -> Option<&Element> {
    let name = format!("lvl{}pPr", level + 1);
    list.elements().find(|e| local(&e.name) == name)
}

/// A chain of list styles, bottom first: fold them into the style of one
/// paragraph level.
pub fn fold(chain: &[&Element], level: u8) -> ParaStyle {
    let mut style = ParaStyle::default();
    for list in chain {
        // `a:defPPr` applies to every level, before the level's own.
        if let Some(def) = list.child("defPPr") {
            overlay_para(&mut style, def);
        }
        if let Some(lvl) = level_of(list, level) {
            overlay_para(&mut style, lvl);
        }
    }
    style
}

/// A paragraph's style: the chain's level, then the paragraph's own
/// properties.
pub fn paragraph_style(chain: &[&Element], paragraph: &Paragraph) -> ParaStyle {
    let mut style = fold(chain, paragraph.props.level);
    if let Some(ppr) = &paragraph.props.xml {
        overlay_para(&mut style, ppr);
    }
    if let Some(align) = paragraph.props.align {
        style.align = align;
    }
    style
}

/// How a bullet number is written in a numbering scheme.
pub fn number_text(scheme: &str, n: u32) -> String {
    let roman = |mut n: u32, upper: bool| {
        let table = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        let mut out = String::new();
        for (value, glyph) in table {
            while n >= value {
                out.push_str(glyph);
                n -= value;
            }
        }
        if upper { out.to_uppercase() } else { out }
    };
    let alpha = |n: u32, upper: bool| {
        let base = if upper { b'A' } else { b'a' };
        let letter = (base + ((n.max(1) - 1) % 26) as u8) as char;
        letter.to_string().repeat(((n.max(1) - 1) / 26 + 1) as usize)
    };
    let body = if scheme.starts_with("romanUc") {
        roman(n, true)
    } else if scheme.starts_with("romanLc") {
        roman(n, false)
    } else if scheme.starts_with("alphaUc") {
        alpha(n, true)
    } else if scheme.starts_with("alphaLc") {
        alpha(n, false)
    } else {
        n.to_string()
    };
    if scheme.ends_with("ParenBoth") {
        format!("({body})")
    } else if scheme.ends_with("ParenR") {
        format!("{body})")
    } else if scheme.ends_with("Plain") {
        body
    } else {
        format!("{body}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(xml: &str) -> Element {
        adk_core::xml::parse(xml.as_bytes()).unwrap().root
    }

    #[test]
    fn levels_fold_from_the_bottom_up() {
        let master = parse(
            r#"<p:bodyStyle xmlns:a="a" xmlns:p="p"><a:lvl1pPr marL="228600" indent="-228600"><a:buChar char="o"/><a:defRPr sz="2800" b="0"><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr><a:lvl2pPr marL="685800"><a:defRPr sz="2400"/></a:lvl2pPr></p:bodyStyle>"#,
        );
        let layout = parse(r#"<a:lstStyle xmlns:a="a"><a:lvl1pPr algn="ctr"><a:buNone/><a:defRPr sz="4000" b="1"/></a:lvl1pPr></a:lstStyle>"#);
        let first = fold(&[&master, &layout], 0);
        assert_eq!(first.run.size, 4000);
        assert!(first.run.bold);
        assert_eq!(first.align, Align::Centre);
        assert_eq!(first.bullet, Bullet::None);
        assert_eq!(first.margin, 228_600);
        let second = fold(&[&master, &layout], 1);
        assert_eq!(second.run.size, 2400);
        assert_eq!(second.margin, 685_800);
    }

    #[test]
    fn numbering_schemes_are_written_as_powerpoint_writes_them() {
        assert_eq!(number_text("arabicPeriod", 3), "3.");
        assert_eq!(number_text("romanUcPeriod", 4), "IV.");
        assert_eq!(number_text("alphaLcParenR", 2), "b)");
        assert_eq!(number_text("arabicParenBoth", 12), "(12)");
        assert_eq!(number_text("alphaUcPeriod", 27), "AA.");
    }
}
