//! Text laid out: paragraphs broken into lines that fit their box, every
//! piece placed, in EMU from the top left of the text rectangle.

use adk_core::text::{Align, Anchor, Run, TextBody};
use adk_core::xml::Element;

use crate::colour::{Palette, Rgba};
use crate::fonts;
use crate::style::{Bullet, ParaStyle, RunStyle, Spacing, number_text, overlay_run_props, paragraph_style};

/// EMU in a point.
pub const PT: f64 = 12_700.0;

/// One piece of a line, in one style.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    pub x: f64,
    pub width: f64,
    /// The face as installed, not as the deck names it.
    pub family: String,
    /// EMU.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub colour: Rgba,
    /// Raised (positive) or lowered, EMU.
    pub shift: f64,
    pub highlight: Option<Rgba>,
    /// Extra space after each character, EMU.
    pub spacing: f64,
    pub shadow: bool,
    /// The paragraph and the character range in it this piece shows.
    pub paragraph: usize,
    pub range: (usize, usize),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// The top of the line and its baseline, EMU from the top of the text.
    pub top: f64,
    pub baseline: f64,
    pub height: f64,
    pub pieces: Vec<Piece>,
    pub paragraph: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Laid {
    pub lines: Vec<Line>,
    /// Everything's height, before anchoring.
    pub height: f64,
    /// How far down the text was moved to anchor it.
    pub offset: f64,
}

/// What a text body is laid out within and against.
pub struct Frame<'a> {
    pub width: f64,
    pub height: f64,
    pub wrap: bool,
    pub anchor: Anchor,
    /// `normAutofit fontScale` and `lnSpcReduction`, as shares.
    pub font_scale: f64,
    pub line_reduction: f64,
    pub chain: &'a [&'a Element],
    pub palette: Palette<'a>,
    /// What a theme typeface reference stands for.
    pub typeface: &'a dyn Fn(&str) -> String,
    /// The colour text takes when no level names one, usually `tx1`.
    pub default_colour: Rgba,
    pub slide_number: usize,
    /// The colour of a hyperlink, `hlink`.
    pub link_colour: Rgba,
}

/// A run of characters in one style, before breaking.
struct Span {
    text: String,
    style: RunStyle,
    start: usize,
    forced_break: bool,
}

fn spacing_emu(s: Spacing, font: f64, reduction: f64) -> f64 {
    match s {
        Spacing::Percent(p) => font * 1.2 * (f64::from(p) / 100_000.0 - reduction).max(0.0),
        Spacing::Points(p) => f64::from(p) / 100.0 * PT,
    }
}

/// Lay out a text body.
pub fn lay_out(body: &TextBody, frame: &Frame<'_>) -> Laid {
    let mut out = Laid::default();
    let mut y = 0.0;
    // Auto numbers count per level, and restart when the scheme changes.
    let mut counters: Vec<(u8, String, u32)> = Vec::new();
    for (pi, paragraph) in body.paragraphs.iter().enumerate() {
        let style: ParaStyle = paragraph_style(frame.chain, paragraph);
        let mut spans = Vec::new();
        let mut at = 0;
        for run in &paragraph.runs {
            let mut rs = style.run.clone();
            overlay_run_props(&mut rs, run.props());
            let (text, forced) = match run {
                Run::Text { text, .. } => (text.clone(), false),
                Run::Field { kind, text, .. } if kind == "slidenum" => {
                    let _ = text;
                    (frame.slide_number.to_string(), false)
                }
                Run::Field { text, .. } => (text.clone(), false),
                Run::Break { .. } => (String::new(), true),
                Run::Other { .. } => (String::new(), false),
            };
            let len = run.text().chars().count();
            spans.push(Span { text, style: rs, start: at, forced_break: forced });
            at += len;
        }
        // An empty paragraph is as tall as its end mark.
        let mut end_style = style.run.clone();
        if let Some(end) = &paragraph.end {
            overlay_run_props(&mut end_style, end);
        }
        let size_of = |rs: &RunStyle| f64::from(rs.size) / 100.0 * PT * frame.font_scale;
        let first_size = spans.iter().find(|s| !s.text.is_empty()).map_or_else(|| size_of(&end_style), |s| size_of(&s.style));
        if pi > 0 {
            y += spacing_emu(style.before, first_size, 0.0);
        } else if let Spacing::Points(_) = style.before {
            // PowerPoint ignores space before the first paragraph.
        }

        // The bullet, if the paragraph has text.
        let has_text = spans.iter().any(|s| !s.text.trim().is_empty());
        let bullet_text = if has_text {
            match &style.bullet {
                Bullet::None => None,
                Bullet::Char { ch, font } => Some((ch.clone(), font.clone())),
                Bullet::Number { scheme, start } => {
                    let level = paragraph.props.level;
                    counters.retain(|(l, _, _)| *l <= level);
                    let n = match counters.iter_mut().find(|(l, s, _)| *l == level && s == scheme) {
                        Some(entry) => {
                            entry.2 += 1;
                            entry.2
                        }
                        None => {
                            counters.retain(|(l, _, _)| *l != level);
                            counters.push((level, scheme.clone(), *start));
                            *start
                        }
                    };
                    Some((number_text(scheme, n), None))
                }
            }
        } else {
            None
        };
        if !matches!(style.bullet, Bullet::Number { .. }) && has_text {
            counters.retain(|(l, _, _)| *l < paragraph.props.level);
        }

        let margin = style.margin as f64;
        // A bullet hangs at the indent and the text starts at the margin;
        // with no hanging indent the text follows the bullet.
        let bullet_at = (margin + style.indent as f64).max(0.0);
        let first_x = match &bullet_text {
            Some(_) if style.indent < 0 => margin,
            Some(_) => bullet_at + size_of(&style.run) * 0.75,
            None => bullet_at,
        };
        let avail = |first: bool| {
            let start = if first { first_x } else { margin };
            if frame.wrap { (frame.width - start).max(PT * 4.0) } else { f64::INFINITY }
        };

        // Break into lines: words of pieces.
        let mut lines: Vec<Vec<Piece>> = vec![Vec::new()];
        let mut line_w = 0.0f64;
        let mut first = true;
        let make_piece = |text: &str, rs: &RunStyle, start: usize, end: usize| -> Piece {
            let family = fonts::family(&(frame.typeface)(&rs.latin));
            let size = size_of(rs) * if rs.baseline != 0 { 0.66 } else { 1.0 };
            let metrics = fonts::metrics(&family, rs.bold, rs.italic);
            let shown: String = if rs.caps { text.to_uppercase() } else { text.to_string() };
            let spacing = f64::from(rs.spacing) / 100.0 * PT * shown.chars().count() as f64;
            let width = metrics.width(&shown, size) + spacing;
            let mut colour = rs.colour.as_ref().map_or(frame.default_colour, |c| frame.palette.resolve(c, None));
            let mut underline = rs.underline;
            if rs.link.is_some() && rs.colour.is_none() {
                colour = frame.link_colour;
                underline = true;
            }
            Piece {
                text: shown,
                x: 0.0,
                width,
                family,
                size,
                bold: rs.bold,
                italic: rs.italic,
                underline,
                strike: rs.strike,
                colour,
                shift: f64::from(rs.baseline) / 100_000.0 * size_of(rs),
                highlight: rs.highlight.as_ref().map(|c| frame.palette.resolve(c, None)),
                spacing: f64::from(rs.spacing) / 100.0 * PT,
                shadow: rs.shadow,
                paragraph: pi,
                range: (start, end),
            }
        };
        for span in &spans {
            if span.forced_break {
                lines.push(Vec::new());
                line_w = 0.0;
                first = false;
                continue;
            }
            // Words with the space after them, so a break falls after it.
            let chars: Vec<char> = span.text.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let mut j = i;
                while j < chars.len() && !chars[j].is_whitespace() {
                    j += 1;
                }
                while j < chars.len() && chars[j].is_whitespace() && chars[j] != '\n' {
                    j += 1;
                }
                if j == i {
                    j += 1;
                }
                let word: String = chars[i..j].iter().collect();
                let mut piece = make_piece(&word, &span.style, span.start + i, span.start + j);
                let trimmed_w = make_piece(word.trim_end(), &span.style, 0, 0).width;
                let limit = avail(first);
                if line_w + trimmed_w > limit && line_w > 0.0 {
                    lines.push(Vec::new());
                    line_w = 0.0;
                    first = false;
                }
                // A single word wider than the line is broken by characters.
                if trimmed_w > avail(first) && word.chars().count() > 1 {
                    let mut chunk = String::new();
                    let mut chunk_start = span.start + i;
                    for (k, ch) in word.chars().enumerate() {
                        let test = format!("{chunk}{ch}");
                        if make_piece(&test, &span.style, 0, 0).width > avail(first) && !chunk.is_empty() {
                            let p = make_piece(&chunk, &span.style, chunk_start, span.start + i + k);
                            lines.last_mut().expect("never empty").push(p);
                            lines.push(Vec::new());
                            first = false;
                            chunk.clear();
                            chunk_start = span.start + i + k;
                        }
                        chunk.push(ch);
                    }
                    piece = make_piece(&chunk, &span.style, chunk_start, span.start + j);
                    line_w = piece.width;
                    lines.last_mut().expect("never empty").push(piece);
                } else {
                    line_w += piece.width;
                    lines.last_mut().expect("never empty").push(std::mem::replace(&mut piece, make_piece("", &span.style, 0, 0)));
                }
                i = j;
            }
        }

        // Place each line.
        for (li, mut pieces) in lines.into_iter().enumerate() {
            let size = pieces.iter().map(|p| p.size).fold(0.0f64, f64::max).max(if pieces.is_empty() { size_of(&end_style) } else { 0.0 });
            let height = spacing_emu(style.line, size, frame.line_reduction);
            let ascent = size * 0.9;
            let top = y;
            let baseline = top + (height - size * 1.2).max(0.0) * 0.0 + ascent.min(height);
            let start = if li == 0 { first_x } else { margin };
            // Trailing spaces do not count towards alignment.
            let content: f64 = pieces.iter().map(|p| p.width).sum::<f64>()
                - pieces.last().map_or(0.0, |p| {
                    let trimmed = p.text.trim_end();
                    if trimmed.len() == p.text.len() {
                        0.0
                    } else {
                        p.width - fonts::metrics(&p.family, p.bold, p.italic).width(trimmed, p.size)
                    }
                });
            let room = frame.width - start;
            let mut x = start
                + match style.align {
                    Align::Centre => (room - content) / 2.0,
                    Align::Right => room - content,
                    _ => 0.0,
                };
            if !frame.wrap && matches!(style.align, Align::Centre | Align::Right) && room < content {
                // Unwrapped text wider than its box spills both ways from
                // the centre, or leftwards from the right.
            }
            let justify = matches!(style.align, Align::Justify | Align::Distributed);
            let gaps = pieces.iter().filter(|p| p.text.ends_with(' ')).count().saturating_sub(1);
            let extra = if justify && gaps > 0 && li + 1 < usize::MAX { ((room - content) / gaps as f64).max(0.0) } else { 0.0 };
            let is_last_line = false;
            for p in pieces.iter_mut() {
                p.x = x;
                x += p.width;
                if justify && !is_last_line && p.text.ends_with(' ') {
                    x += extra;
                }
            }
            let mut line = Line { top, baseline, height, pieces, paragraph: pi };
            if li == 0
                && let Some((text, font)) = &bullet_text
            {
                let mut rs = spans.iter().find(|s| !s.text.is_empty()).map_or_else(|| style.run.clone(), |s| s.style.clone());
                rs.size = (f64::from(rs.size) * f64::from(style.bullet_size) / 100_000.0) as i32;
                if let Some(face) = font {
                    rs.latin = face.clone();
                }
                rs.underline = false;
                rs.link = None;
                if let Some(c) = &style.bullet_colour {
                    rs.colour = Some(c.clone());
                }
                let mut b = make_piece(text, &rs, 0, 0);
                b.range = (usize::MAX, usize::MAX);
                // The bullet hangs at the first line's indent, left of the margin.
                b.x = bullet_at;
                line.pieces.insert(0, b);
            }
            y += height;
            out.lines.push(line);
        }
        y += spacing_emu(style.after, first_size, 0.0);
    }
    // Justified: the last line of each paragraph was spread too; put it back.
    let last_of: Vec<usize> = {
        let mut v = Vec::new();
        for (i, line) in out.lines.iter().enumerate() {
            if out.lines.get(i + 1).is_none_or(|next| next.paragraph != line.paragraph) {
                v.push(i);
            }
        }
        v
    };
    for i in last_of {
        let line = &mut out.lines[i];
        let mut x = line.pieces.first().map_or(0.0, |p| p.x);
        let skip_bullet = line.pieces.first().is_some_and(|p| p.range.0 == usize::MAX);
        for (k, p) in line.pieces.iter_mut().enumerate() {
            if k == 0 && skip_bullet {
                continue;
            }
            if k == usize::from(skip_bullet) {
                x = p.x;
            }
            p.x = x;
            x += p.width;
        }
    }
    // Words of one style side by side become one piece, so a line is drawn
    // as a few runs of text rather than a word at a time.
    for line in &mut out.lines {
        let mut merged: Vec<Piece> = Vec::with_capacity(line.pieces.len());
        for p in line.pieces.drain(..) {
            if let Some(last) = merged.last_mut()
                && last.range.0 != usize::MAX
                && p.range.0 != usize::MAX
                && last.range.1 == p.range.0
                && (last.x + last.width - p.x).abs() < 1.0
                && last.family == p.family
                && last.size == p.size
                && (last.bold, last.italic, last.underline, last.strike) == (p.bold, p.italic, p.underline, p.strike)
                && last.colour == p.colour
                && last.shift == p.shift
                && last.highlight == p.highlight
                && (last.spacing, last.shadow) == (p.spacing, p.shadow)
            {
                last.text.push_str(&p.text);
                last.width += p.width;
                last.range.1 = p.range.1;
                continue;
            }
            merged.push(p);
        }
        line.pieces = merged;
    }
    out.height = y;
    out.offset = match frame.anchor {
        Anchor::Middle => (frame.height - y) / 2.0,
        Anchor::Bottom => frame.height - y,
        _ => 0.0,
    };
    out
}

/// Where a caret at character `offset` of paragraph `paragraph` would sit,
/// as `(x, top, height)` in the laid text's space.
pub fn caret(laid: &Laid, paragraph: usize, offset: usize) -> Option<(f64, f64, f64)> {
    let mut best = None;
    for line in laid.lines.iter().filter(|l| l.paragraph == paragraph) {
        let top = line.top + laid.offset;
        if line.pieces.iter().all(|p| p.range.0 == usize::MAX) {
            best = Some((line.pieces.last().map_or(0.0, |p| p.x + p.width), top, line.height));
        }
        for p in line.pieces.iter().filter(|p| p.range.0 != usize::MAX) {
            if offset >= p.range.0 && offset <= p.range.1 {
                let take = offset - p.range.0;
                let before: String = p.text.chars().take(take).collect();
                let x = p.x + fonts::metrics(&p.family, p.bold, p.italic).width(&before, p.size);
                return Some((x, top, line.height));
            }
            best = Some((p.x + p.width, top, line.height));
        }
    }
    best
}
