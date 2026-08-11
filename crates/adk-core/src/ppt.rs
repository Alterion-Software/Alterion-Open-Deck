//! PowerPoint 97 to 2003 (.ppt) read: the slide size, and each slide's
//! title and body text, in order, onto Title and Content slides. Pictures,
//! shapes, formatting and notes are not read; the file is opened read only
//! and saved as .pptx.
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
    // Newer writers leave the slide list empty and keep text in drawings.
    if listed.iter().all(|s| s.is_empty()) {
        let drawn: Vec<Texts> = top
            .iter()
            .filter(|r| r.kind == SLIDE)
            .map(|r| {
                let mut t = Vec::new();
                drawing_text(r.body, &mut t);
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
    for texts in &listed {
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
        let mut data = data.to_vec();
        data.resize(data.len().max(4096), 0);
        let size = data.len();
        let data_sectors = size.div_ceil(512);
        // Sector 0: the FAT; sector 1: the directory; then the stream.
        let mut fat = vec![FREE; 128];
        fat[0] = 0xFFFF_FFFD;
        fat[1] = END;
        for i in 0..data_sectors {
            fat[2 + i] = if i + 1 == data_sectors { END } else { (3 + i) as u32 };
        }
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
        dir.extend(entry(name, 2, 2, size as u32));
        dir.resize(512, 0);
        let mut out = header;
        out.extend(fat.iter().flat_map(|v| v.to_le_bytes()));
        out.extend(dir);
        out.extend(&data);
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
}
