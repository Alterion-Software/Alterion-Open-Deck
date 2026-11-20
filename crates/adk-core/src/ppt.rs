//! PowerPoint 97 to 2003 (.ppt) read: the slide size, each slide's title
//! and body text, in order, onto Title and Content slides, and the shapes
//! drawn on each slide besides its placeholders: PNG and JPEG pictures, the
//! common basic shapes with their fill and line colours, and text boxes
//! with their text. Formatting, groups, freeforms, metafile pictures and
//! notes are not read; the file is opened read only and saved as .pptx.
//!
//! A .ppt is a compound file (a small FAT file system in one file) holding
//! a "PowerPoint Document" stream of records. Text is in one of two places:
//! the document's slide list (`SlideListWithText`, older writers), or each
//! slide's drawing (`ClientTextbox`, newer ones). Both are looked at.

use crate::presentation::{LayoutRef, Presentation};
use crate::shape::Shape;
use crate::text::{Paragraph, Run, TextBody};
use crate::units::{Emu, Size};

const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The streams of a compound file, by name.
fn streams(file: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if file.get(..8) != Some(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Err("not a PowerPoint 97 to 2003 file".into());
    }
    let bad = || "the file is damaged".to_string();
    let sector = 1usize << u16_at(file, 30).ok_or_else(bad)?.min(16);
    let mini = 1usize << u16_at(file, 32).ok_or_else(bad)?.min(16);
    let fat_sectors = u32_at(file, 44).ok_or_else(bad)? as usize;
    let dir_start = u32_at(file, 48).ok_or_else(bad)?;
    let cutoff = u32_at(file, 56).ok_or_else(bad)? as u64;
    let minifat_start = u32_at(file, 60).ok_or_else(bad)?;
    let mut difat_next = u32_at(file, 68).ok_or_else(bad)?;
    let sector_bytes = |s: u32| -> Option<&[u8]> {
        let start = (s as usize + 1) * sector;
        file.get(start..start + sector)
    };

    // The FAT, from the header's DIFAT and its continuation sectors.
    let mut fat_list: Vec<u32> = (0..109).filter_map(|i| u32_at(file, 76 + i * 4)).filter(|s| *s != FREE).collect();
    let mut guard = 0;
    while difat_next != END && difat_next != FREE && guard < 10_000 {
        let Some(b) = sector_bytes(difat_next) else { break };
        let n = sector / 4;
        fat_list.extend((0..n - 1).filter_map(|i| u32_at(b, i * 4)).filter(|s| *s != FREE));
        difat_next = u32_at(b, (n - 1) * 4).unwrap_or(END);
        guard += 1;
    }
    fat_list.truncate(fat_sectors);
    let mut fat = Vec::new();
    for s in fat_list {
        let b = sector_bytes(s).ok_or_else(bad)?;
        fat.extend((0..sector / 4).filter_map(|i| u32_at(b, i * 4)));
    }
    let chain = |start: u32| -> Vec<u8> {
        let mut out = Vec::new();
        let mut s = start;
        let mut guard = 0;
        while s != END && s != FREE && (s as usize) < fat.len() && guard < 1_000_000 {
            if let Some(b) = sector_bytes(s) {
                out.extend_from_slice(b);
            }
            s = fat[s as usize];
            guard += 1;
        }
        out
    };

    let dir = chain(dir_start);
    let entries: Vec<(String, u8, u32, u64)> = dir
        .as_chunks::<128>()
        .0
        .iter()
        .map(|e| {
            let len = (u16_at(e, 64).unwrap_or(0) as usize).min(64);
            let name: Vec<u16> = (0..len.saturating_sub(2) / 2).filter_map(|i| u16_at(e, i * 2)).collect();
            (String::from_utf16_lossy(&name), e[66], u32_at(e, 116).unwrap_or(END), u64::from(u32_at(e, 120).unwrap_or(0)))
        })
        .collect();
    let root = entries.first().ok_or_else(bad)?;
    let mini_stream = chain(root.2);
    let minifat: Vec<u32> = chain(minifat_start).as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
    let mini_chain = |start: u32, size: u64| -> Vec<u8> {
        let mut out = Vec::new();
        let mut s = start;
        let mut guard = 0;
        while s != END && s != FREE && (s as usize) < minifat.len() && guard < 1_000_000 {
            let from = s as usize * mini;
            if let Some(b) = mini_stream.get(from..from + mini) {
                out.extend_from_slice(b);
            }
            s = minifat[s as usize];
            guard += 1;
        }
        out.truncate(size as usize);
        out
    };
    Ok(entries
        .iter()
        .skip(1)
        .filter(|(_, kind, ..)| *kind == 2)
        .map(|(name, _, start, size)| {
            let data = if *size < cutoff {
                mini_chain(*start, *size)
            } else {
                let mut d = chain(*start);
                d.truncate(*size as usize);
                d
            };
            (name.clone(), data)
        })
        .collect())
}

/// One record: its type, instance and body.
struct Record<'a> {
    kind: u16,
    instance: u16,
    container: bool,
    body: &'a [u8],
}

fn records(b: &[u8]) -> Vec<Record<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= b.len() {
        let ver_inst = u16_at(b, at).unwrap_or(0);
        let kind = u16_at(b, at + 2).unwrap_or(0);
        let len = u32_at(b, at + 4).unwrap_or(0) as usize;
        let end = (at + 8 + len).min(b.len());
        out.push(Record { kind, instance: ver_inst >> 4, container: ver_inst & 0xF == 0xF, body: &b[at + 8..end] });
        at = end;
    }
    out
}

const DOCUMENT: u16 = 0x03E8;
const DOCUMENT_ATOM: u16 = 0x03E9;
const SLIDE: u16 = 0x03EE;
const SLIDE_LIST: u16 = 0x0FF0;
const SLIDE_PERSIST: u16 = 0x03F3;
const TEXT_HEADER: u16 = 0x0F9F;
const TEXT_CHARS: u16 = 0x0FA0;
const TEXT_BYTES: u16 = 0x0FA8;
const DRAWING_GROUP: u16 = 0x040B;
const SP_CONTAINER: u16 = 0xF004;
const FBSE: u16 = 0xF007;
const FSP: u16 = 0xF00A;
const FOPT: u16 = 0xF00B;
const CLIENT_TEXTBOX: u16 = 0xF00D;
const CLIENT_ANCHOR: u16 = 0xF010;
const CLIENT_DATA: u16 = 0xF011;
const PLACEHOLDER_ATOM: u16 = 0x0BC3;

/// One shape from a slide's drawing (`OfficeArtSpContainer`).
#[derive(Debug, Default)]
struct Drawn {
    /// `OfficeArtFSP` instance: the shape type (1 rectangle, 3 ellipse,
    /// 75 picture frame, 202 text box and so on).
    kind: u16,
    /// Left, top, right, bottom in master units.
    anchor: Option<(i64, i64, i64, i64)>,
    placeholder: bool,
    texts: Texts,
    /// Some(None) for no fill, Some(colour) for a fill colour.
    fill: Option<Option<u32>>,
    line: Option<Option<u32>>,
    /// `pib`: which picture in the document's store, from 1.
    blip: Option<u32>,
}

/// `OfficeArtCOLORREF` as RGB, unless it names a scheme or system colour.
fn colour_ref(v: u32) -> Option<u32> {
    if (v >> 24) & 0x18 != 0 {
        return None;
    }
    Some(((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF))
}

fn i16_at(b: &[u8], at: usize) -> Option<i64> {
    Some(i64::from(i16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?)))
}

fn i32_at(b: &[u8], at: usize) -> Option<i64> {
    Some(i64::from(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?)))
}

/// Every shape under `b` with an anchor on the slide, in drawing order.
/// Groups, the drawing's own background and deleted shapes are passed
/// over, and so are shapes inside groups (they are placed in the group's
/// space, not the slide's).
fn drawn_shapes(b: &[u8], out: &mut Vec<Drawn>) {
    for r in records(b) {
        if r.kind != SP_CONTAINER {
            if r.container {
                drawn_shapes(r.body, out);
            }
            continue;
        }
        let mut d = Drawn::default();
        let mut skip = false;
        for c in records(r.body) {
            match c.kind {
                FSP => {
                    d.kind = c.instance;
                    let flags = u32_at(c.body, 4).unwrap_or(0);
                    // Group, child, patriarch, deleted, background.
                    skip = flags & (0x1 | 0x2 | 0x4 | 0x8 | 0x400) != 0;
                }
                FOPT => {
                    for i in 0..usize::from(c.instance) {
                        let (Some(id), Some(v)) = (u16_at(c.body, i * 6), u32_at(c.body, i * 6 + 2)) else { break };
                        match id & 0x3FFF {
                            0x0104 => d.blip = Some(v),
                            0x0181 => {
                                if d.fill != Some(None) {
                                    d.fill = Some(colour_ref(v));
                                }
                            }
                            0x01BF if v & 0x0010_0000 != 0 && v & 0x10 == 0 => d.fill = Some(None),
                            0x01C0 => {
                                if d.line != Some(None) {
                                    d.line = Some(colour_ref(v));
                                }
                            }
                            0x01FF if v & 0x0008_0000 != 0 && v & 0x08 == 0 => d.line = Some(None),
                            _ => {}
                        }
                    }
                }
                CLIENT_ANCHOR => {
                    d.anchor = if c.body.len() >= 16 {
                        (|| Some((i32_at(c.body, 4)?, i32_at(c.body, 0)?, i32_at(c.body, 8)?, i32_at(c.body, 12)?)))()
                    } else {
                        (|| Some((i16_at(c.body, 2)?, i16_at(c.body, 0)?, i16_at(c.body, 4)?, i16_at(c.body, 6)?)))()
                    };
                }
                CLIENT_DATA => d.placeholder = has_record(c.body, PLACEHOLDER_ATOM),
                CLIENT_TEXTBOX => drawing_text(c.body, &mut d.texts),
                _ => {}
            }
        }
        if !skip && d.anchor.is_some() {
            out.push(d);
        }
    }
}

fn has_record(b: &[u8], kind: u16) -> bool {
    records(b).iter().any(|r| r.kind == kind || (r.container && has_record(r.body, kind)))
}

/// The document's pictures, by `pib` from 1: the bytes and extension of
/// each PNG or JPEG in its picture store (others are None).
fn pictures(doc: &Record, pictures_stream: Option<&[u8]>) -> Vec<Option<(Vec<u8>, &'static str)>> {
    fn entries<'a>(b: &'a [u8], out: &mut Vec<&'a [u8]>) {
        for r in records(b) {
            if r.kind == FBSE {
                out.push(r.body);
            } else if r.container {
                entries(r.body, out);
            }
        }
    }
    let mut found = Vec::new();
    for g in records(doc.body).iter().filter(|r| r.kind == DRAWING_GROUP) {
        entries(g.body, &mut found);
    }
    found
        .into_iter()
        .map(|fbse| {
            let name_len = usize::from(*fbse.get(33)?);
            let embedded = fbse.get(36 + name_len..).filter(|b| b.len() >= 8);
            let blip = match embedded {
                Some(b) => b,
                None => pictures_stream?.get(u32_at(fbse, 28)? as usize..)?,
            };
            blip_bytes(blip)
        })
        .collect()
}

/// A PNG or JPEG blip record's picture.
fn blip_bytes(b: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let r = records(b).into_iter().next()?;
    let (ext, two_ids) = match r.kind {
        0xF01E => ("png", r.instance == 0x6E1),
        0xF01D | 0xF02A => ("jpg", matches!(r.instance, 0x46B | 0x6E3)),
        _ => return None,
    };
    let start = 16 + if two_ids { 16 } else { 0 } + 1;
    let data = r.body.get(start..)?.to_vec();
    crate::edit::image_size(&data).map(|_| (data, ext))
}

/// The DrawingML preset for an `OfficeArtFSP` shape type, for the common
/// basic shapes.
fn preset_for(kind: u16) -> Option<&'static str> {
    Some(match kind {
        1 => "rect",
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        8 => "trapezoid",
        9 => "hexagon",
        10 => "octagon",
        12 => "star5",
        13 => "rightArrow",
        20 => "line",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        74 => "heart",
        _ => return None,
    })
}

/// Put a slide's drawn shapes (not its placeholders) on slide `index`.
fn place_drawn(pres: &mut Presentation, index: usize, drawn: &[Drawn], pictures: &[Option<(Vec<u8>, &'static str)>]) {
    use crate::shape::Fill;
    use crate::theme::Colour;
    let emu = |v: i64| v * 914_400 / 576;
    for d in drawn.iter().filter(|d| !d.placeholder) {
        let Some((l, t, r, b)) = d.anchor else { continue };
        let xfrm = crate::shape::Xfrm::new(emu(l), emu(t), emu((r - l).max(0)), emu((b - t).max(0)));
        if let Some((bytes, ext)) = d.blip.and_then(|n| pictures.get((n as usize).checked_sub(1)?)).and_then(Option::as_ref) {
            crate::edit::add_picture(pres, index, bytes.clone(), ext, xfrm, &format!("Picture.{ext}"));
            continue;
        }
        let text: Vec<&str> = d.texts.iter().map(|(_, t)| t.as_str()).collect();
        let text = text.join("\r");
        let Some(slide) = pres.slide_mut(index) else { return };
        let id = slide.next_shape_id();
        let mut shape = match preset_for(d.kind) {
            Some(preset) if d.kind != 202 => crate::shape::new_preset(id, preset, "Shape", xfrm),
            // A text box, or a shape this does not draw that has text.
            _ if !text.is_empty() => crate::shape::new_text_box(id, xfrm),
            _ => continue,
        };
        if let Shape::Sp(sp) = &mut shape {
            if let Some(fill) = d.fill {
                sp.props.fill = Some(fill.map_or(Fill::None, |rgb| Fill::Solid(Colour::srgb(rgb))));
            }
            if let Some(line) = d.line {
                let mut ln = sp.props.line.clone().unwrap_or_default();
                ln.fill = Some(line.map_or(Fill::None, |rgb| Fill::Solid(Colour::srgb(rgb))));
                sp.props.line = Some(ln);
            }
            if !text.is_empty() {
                let body = sp.text.get_or_insert_with(TextBody::empty);
                set_lines(body, &text);
            }
        }
        slide.tree.push(shape);
    }
}

fn text_of(r: &Record) -> Option<String> {
    match r.kind {
        TEXT_CHARS => Some(String::from_utf16_lossy(&r.body.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())),
        TEXT_BYTES => Some(r.body.iter().map(|b| char::from(*b)).collect()),
        _ => None,
    }
}

/// Text of a slide: (is title, text) in the order found.
type Texts = Vec<(bool, String)>;

/// Text in drawings: every header then text pair under `b`.
fn drawing_text(b: &[u8], out: &mut Texts) {
    let list = records(b);
    let mut kind = 1u32;
    for r in &list {
        if r.kind == TEXT_HEADER {
            kind = u32_at(r.body, 0).unwrap_or(1);
        } else if let Some(t) = text_of(r) {
            out.push((kind == 0 || kind == 6, t));
        } else if r.container {
            drawing_text(r.body, out);
        }
    }
}

/// Read a .ppt file.
pub fn read(bytes: &[u8]) -> Result<Presentation, String> {
    let streams = streams(bytes)?;
    let doc = streams.iter().find(|(n, _)| n == "PowerPoint Document").map(|(_, d)| d.as_slice()).ok_or("the file has no PowerPoint document")?;
    let top = records(doc);

    let mut size = None;
    let mut listed: Vec<Texts> = Vec::new();
    for r in top.iter().filter(|r| r.kind == DOCUMENT) {
        for c in records(r.body) {
            if c.kind == DOCUMENT_ATOM
                && let (Some(x), Some(y)) = (u32_at(c.body, 0), u32_at(c.body, 4))
            {
                // Master units: 576 to the inch.
                size = Some(Size { cx: Emu(i64::from(x) * 914_400 / 576), cy: Emu(i64::from(y) * 914_400 / 576) });
            }
            if c.kind == SLIDE_LIST && c.instance == 0 && listed.is_empty() {
                let mut kind = 1u32;
                for a in records(c.body) {
                    match a.kind {
                        SLIDE_PERSIST => listed.push(Vec::new()),
                        TEXT_HEADER => kind = u32_at(a.body, 0).unwrap_or(1),
                        _ => {
                            if let (Some(t), Some(slide)) = (text_of(&a), listed.last_mut()) {
                                slide.push((kind == 0 || kind == 6, t));
                            }
                        }
                    }
                }
            }
        }
    }
    let drawings: Vec<Vec<Drawn>> = top
        .iter()
        .filter(|r| r.kind == SLIDE)
        .map(|r| {
            let mut d = Vec::new();
            drawn_shapes(r.body, &mut d);
            d
        })
        .collect();
    let stored = top.iter().find(|r| r.kind == DOCUMENT).map(|d| pictures(d, streams.iter().find(|(n, _)| n == "Pictures").map(|(_, b)| b.as_slice()))).unwrap_or_default();
    // Newer writers leave the slide list empty and keep text in drawings,
    // in the placeholders' text boxes.
    if listed.iter().all(|s| s.is_empty()) {
        let drawn: Vec<Texts> = top
            .iter()
            .filter(|r| r.kind == SLIDE)
            .zip(&drawings)
            .map(|(r, shapes)| {
                let mut t: Texts = shapes.iter().filter(|d| d.placeholder).flat_map(|d| d.texts.clone()).collect();
                // A drawing with no shape records to go by: all its text.
                if shapes.is_empty() {
                    drawing_text(r.body, &mut t);
                }
                t
            })
            .collect();
        if !drawn.is_empty() {
            listed = drawn;
        }
    }
    if listed.is_empty() {
        return Err("no slides were found in the file".into());
    }

    let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
    if let Some(size) = size.filter(|s| s.cx.0 > 0 && s.cy.0 > 0) {
        pres.slide_size = size;
    }
    let layouts = pres.layouts();
    let pick = |name: &str| layouts.iter().find(|(_, n)| n == name).map(|(r, _)| *r);
    let content = pick("Title and Content").unwrap_or(LayoutRef { master: 0, layout: 0 });
    let title_only = pick("Title Only").unwrap_or(content);
    for (n, texts) in listed.iter().enumerate() {
        let has_body = texts.iter().any(|(title, _)| !title);
        let at = pres.slides.len().checked_sub(1);
        let index = pres.add_slide(if has_body { content } else { title_only }, at).map_err(|e| format!("{e:?}"))?;
        let Some(slide) = pres.slide_mut(index) else { continue };
        let title: Vec<&str> = texts.iter().filter(|(t, _)| *t).map(|(_, s)| s.as_str()).collect();
        let body: Vec<&str> = texts.iter().filter(|(t, _)| !t).map(|(_, s)| s.as_str()).collect();
        for shape in &mut slide.tree {
            let Some(ph) = shape.placeholder().cloned() else { continue };
            let text = if ph.is_title() { title.join(" ") } else { body.join("\r") };
            if text.is_empty() {
                continue;
            }
            if let Some(b) = shape.text_mut() {
                set_lines(b, &text);
            }
        }
        slide.tree.retain(|s: &Shape| s.placeholder().is_none_or(|p| p.is_title() || has_body));
        if let Some(drawn) = drawings.get(n) {
            place_drawn(&mut pres, index, drawn, &stored);
        }
    }
    let _ = pres.delete_slide(0);
    pres.sections.clear();
    Ok(pres)
}

/// Put `text` in a body, a paragraph for each line (PowerPoint 97 ends a
/// paragraph with a carriage return, and a line inside one with 0x0B).
fn set_lines(body: &mut TextBody, text: &str) {
    let first = body.paragraphs.first().cloned().unwrap_or_default();
    body.paragraphs = text
        .split(['\r', '\n'])
        .map(|line| {
            let mut p = Paragraph { props: first.props.clone(), runs: Vec::new(), end: first.end.clone() };
            for (i, part) in line.split('\u{0B}').enumerate() {
                if i > 0 {
                    p.runs.push(Run::Break { props: Default::default() });
                }
                if !part.is_empty() {
                    p.runs.push(Run::Text { props: Default::default(), text: part.to_string() });
                }
            }
            p
        })
        .collect();
    if body.paragraphs.is_empty() {
        body.paragraphs.push(Paragraph::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u16, instance: u16, container: bool, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&((instance << 4) | if container { 0xF } else { 0 }).to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    /// A compound file of 512-byte sectors holding one stream, big enough
    /// to skip the mini stream.
    fn compound(name: &str, data: &[u8]) -> Vec<u8> {
        compound_of(&[(name, data)])
    }

    /// The same with several streams, one after the other.
    fn compound_of(streams: &[(&str, &[u8])]) -> Vec<u8> {
        // Sector 0: the FAT; sector 1: the directory; then the streams.
        let mut fat = vec![FREE; 128];
        fat[0] = 0xFFFF_FFFD;
        fat[1] = END;
        let mut body = Vec::new();
        let mut placed = Vec::new();
        for (name, data) in streams {
            let mut data = data.to_vec();
            data.resize(data.len().max(4096).div_ceil(512) * 512, 0);
            let first = 2 + body.len() / 512;
            let count = data.len() / 512;
            for i in 0..count {
                fat[first + i] = if i + 1 == count { END } else { (first + i + 1) as u32 };
            }
            placed.push((*name, first as u32, data.len() as u32));
            body.extend(data);
        }
        let data_sectors = body.len() / 512;
        let mut header = vec![0u8; 512];
        header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        header[26..28].copy_from_slice(&3u16.to_le_bytes());
        header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
        header[30..32].copy_from_slice(&9u16.to_le_bytes());
        header[32..34].copy_from_slice(&6u16.to_le_bytes());
        header[44..48].copy_from_slice(&1u32.to_le_bytes());
        header[48..52].copy_from_slice(&1u32.to_le_bytes());
        header[56..60].copy_from_slice(&4096u32.to_le_bytes());
        header[60..64].copy_from_slice(&END.to_le_bytes());
        header[68..72].copy_from_slice(&END.to_le_bytes());
        for i in 0..109 {
            header[76 + i * 4..80 + i * 4].copy_from_slice(&FREE.to_le_bytes());
        }
        header[76..80].copy_from_slice(&0u32.to_le_bytes());
        let entry = |name: &str, kind: u8, start: u32, size: u32| {
            let mut e = vec![0u8; 128];
            let units: Vec<u16> = name.encode_utf16().chain([0]).collect();
            for (i, u) in units.iter().enumerate() {
                e[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
            }
            e[64..66].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
            e[66] = kind;
            e[116..120].copy_from_slice(&start.to_le_bytes());
            e[120..124].copy_from_slice(&size.to_le_bytes());
            e
        };
        let mut dir = entry("Root Entry", 5, END, 0);
        for (name, start, size) in placed {
            dir.extend(entry(name, 2, start, size));
        }
        dir.resize(512, 0);
        let mut out = header;
        out.extend(fat.iter().flat_map(|v| v.to_le_bytes()));
        out.extend(dir);
        out.extend(&body);
        out.resize(512 * (3 + data_sectors), 0);
        out
    }

    #[test]
    fn titles_and_bodies_come_from_the_slide_list() {
        let chars = |s: &str| s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>();
        let mut list = Vec::new();
        for (title, body) in [("Agenda", "One\rTwo"), ("Thanks", "")] {
            list.extend(record(SLIDE_PERSIST, 0, false, &[0; 20]));
            list.extend(record(TEXT_HEADER, 0, false, &0u32.to_le_bytes()));
            list.extend(record(TEXT_CHARS, 0, false, &chars(title)));
            if !body.is_empty() {
                list.extend(record(TEXT_HEADER, 0, false, &1u32.to_le_bytes()));
                list.extend(record(TEXT_BYTES, 0, false, body.as_bytes()));
            }
        }
        let mut atom = Vec::new();
        atom.extend((5760u32).to_le_bytes());
        atom.extend((3240u32).to_le_bytes());
        atom.resize(40, 0);
        let mut doc_body = record(DOCUMENT_ATOM, 0, false, &atom);
        doc_body.extend(record(SLIDE_LIST, 0, true, &list));
        let stream = record(DOCUMENT, 0, true, &doc_body);
        let file = compound("PowerPoint Document", &stream);

        let pres = read(&file).unwrap();
        assert_eq!(pres.slides.len(), 2);
        assert_eq!(pres.slide_size.cx.0, 5760 * 914_400 / 576);
        assert_eq!(pres.slide(0).unwrap().title().as_deref(), Some("Agenda"));
        let body = pres.slide(0).unwrap().tree.iter().filter(|s| s.placeholder().is_some_and(|p| !p.is_title())).filter_map(Shape::text).map(TextBody::plain_text).collect::<Vec<_>>();
        assert_eq!(body, vec!["One\nTwo".to_string()]);
        assert_eq!(pres.slide(1).unwrap().title().as_deref(), Some("Thanks"));
        assert!(read(b"not a compound file at all").is_err());
    }

    #[test]
    fn pictures_shapes_and_text_boxes_come_from_the_drawing() {
        let chars = |s: &str| s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(4u32.to_be_bytes());
        png.extend(3u32.to_be_bytes());
        png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let mut blip_body = vec![0u8; 17];
        blip_body.extend(&png);
        let pictures_stream = record(0xF01E, 0x6E0, false, &blip_body);
        let mut fbse = vec![0u8; 36];
        fbse[28..32].copy_from_slice(&0u32.to_le_bytes());
        let store = record(0xF001, 1, true, &record(FBSE, 6, false, &fbse));
        let group = record(DRAWING_GROUP, 0, true, &record(0xF000, 0, true, &store));

        let anchor = |l: i16, t: i16, r: i16, b: i16| [t, l, r, b].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let shape = |kind: u16, opts: &[(u16, u32)], anchor_body: Vec<u8>, extra: Vec<u8>| {
            let mut fsp = 1024u32.to_le_bytes().to_vec();
            fsp.extend(0xA00u32.to_le_bytes());
            let mut body = record(FSP, kind, false, &fsp);
            let fopt: Vec<u8> = opts.iter().flat_map(|(id, v)| id.to_le_bytes().into_iter().chain(v.to_le_bytes())).collect();
            body.extend(record(FOPT, opts.len() as u16, false, &fopt));
            body.extend(record(CLIENT_ANCHOR, 0, false, &anchor_body));
            body.extend(extra);
            record(SP_CONTAINER, 0, true, &body)
        };
        let mut tree = Vec::new();
        // The title placeholder, with its text in the drawing.
        let mut title_text = record(TEXT_HEADER, 0, false, &0u32.to_le_bytes());
        title_text.extend(record(TEXT_CHARS, 0, false, &chars("Results")));
        let mut title_extra = record(CLIENT_DATA, 0, true, &record(PLACEHOLDER_ATOM, 0, false, &[0; 8]));
        title_extra.extend(record(CLIENT_TEXTBOX, 0, true, &title_text));
        tree.extend(shape(1, &[], anchor(100, 50, 5000, 500), title_extra));
        tree.extend(shape(75, &[(0x4104, 1)], anchor(576, 576, 1152, 1008), Vec::new()));
        tree.extend(shape(3, &[(0x0181, 0x0000FF), (0x01FF, 0x0008_0000)], anchor(1500, 1000, 2076, 1576), Vec::new()));
        let mut note = record(TEXT_HEADER, 0, false, &4u32.to_le_bytes());
        note.extend(record(TEXT_BYTES, 0, false, b"Source: survey"));
        tree.extend(shape(202, &[], anchor(100, 3000, 3000, 3200), record(CLIENT_TEXTBOX, 0, true, &note)));
        let drawing = record(0x040C, 0, true, &record(0xF002, 0, true, &record(0xF003, 0, true, &tree)));
        let slide = record(SLIDE, 0, true, &drawing);

        let mut atom = Vec::new();
        atom.extend((5760u32).to_le_bytes());
        atom.extend((3240u32).to_le_bytes());
        atom.resize(40, 0);
        let mut doc_body = record(DOCUMENT_ATOM, 0, false, &atom);
        doc_body.extend(group);
        let mut stream = record(DOCUMENT, 0, true, &doc_body);
        stream.extend(slide);
        let file = compound_of(&[("PowerPoint Document", &stream), ("Pictures", &pictures_stream)]);

        let pres = read(&file).unwrap();
        assert_eq!(pres.slides.len(), 1);
        let slide = pres.slide(0).unwrap();
        assert_eq!(slide.title().as_deref(), Some("Results"));
        let picture = slide.tree.iter().find(|s| matches!(s, Shape::Pic(_))).expect("the picture came in");
        assert_eq!(picture.xfrm().map(|x| (x.off.x.0, x.ext.cx.0)), Some((914_400, 914_400)));
        let oval = slide.tree.iter().find_map(|s| match s {
            Shape::Sp(sp) if sp.props.geometry.as_ref().is_some_and(|g| format!("{g:?}").contains("ellipse")) => Some(sp),
            _ => None,
        });
        let oval = oval.expect("the ellipse came in");
        assert_eq!(oval.props.fill, Some(crate::shape::Fill::Solid(crate::theme::Colour::srgb(0xFF0000))));
        assert_eq!(oval.props.line.as_ref().and_then(|l| l.fill.clone()), Some(crate::shape::Fill::None));
        assert!(slide.tree.iter().filter_map(Shape::text).any(|t| t.plain_text() == "Source: survey"));
        // The title's text is not drawn twice.
        assert_eq!(slide.tree.iter().filter_map(Shape::text).filter(|t| t.plain_text() == "Results").count(), 1);
    }
}
