//! Sections, from `p14:sectionLst` in `presentation.xml`'s extension list.
//!
//! A section names the slides it holds by `p:sldId id`. The model is the
//! truth: the writer makes the list from it, a slide no section names joins
//! the section of the slide before it, and a deck with no sections writes no
//! list.

use crate::presentation::Presentation;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    pub name: String,
    /// The section's GUID, braces and all, as PowerPoint writes it.
    pub id: String,
    /// `p14:sldId id`, the slide ids in the section, in order.
    pub slide_ids: Vec<u32>,
}

/// Which section each slide is in, by index into `pres.sections`. A slide
/// no section names follows the slide before it, the first into the first.
pub fn owners(pres: &Presentation) -> Vec<usize> {
    let mut owner: Vec<usize> = Vec::with_capacity(pres.slides.len());
    for slide in &pres.slides {
        let found = pres.sections.iter().position(|s| s.slide_ids.contains(&slide.id));
        owner.push(found.unwrap_or_else(|| owner.last().copied().unwrap_or(0)));
    }
    owner
}

/// Make every section list exactly its slides, in deck order.
pub fn normalise(pres: &mut Presentation) {
    if pres.sections.is_empty() {
        return;
    }
    let owner = owners(pres);
    for (i, section) in pres.sections.iter_mut().enumerate() {
        section.slide_ids = pres.slides.iter().zip(&owner).filter(|(_, o)| **o == i).map(|(s, _)| s.id).collect();
    }
}

/// A GUID for a new section, unique within the deck.
fn new_id(pres: &Presentation, name: &str) -> String {
    let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes().chain(pres.sections.len().to_le_bytes()) {
        seed ^= u64::from(b);
        seed = seed.wrapping_mul(0x0100_0000_01b3);
    }
    loop {
        let a = seed;
        let b = seed.rotate_left(29).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let id = format!(
            "{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}}}",
            (a >> 32) as u32,
            (a >> 16) as u16,
            (a & 0xfff) as u16,
            (b >> 52) as u16 & 0xfff,
            b & 0xffff_ffff_ffff
        );
        if !pres.sections.iter().any(|s| s.id == id) {
            return id;
        }
        seed = seed.wrapping_add(1);
    }
}

/// Add Section: a new section starting at slide `at`. With no sections yet,
/// the slides before it go in a "Default Section".
pub fn add(pres: &mut Presentation, at: usize, name: &str) -> usize {
    normalise(pres);
    if pres.sections.is_empty() {
        let id = new_id(pres, "Default Section");
        pres.sections.push(Section { name: "Default Section".into(), id, slide_ids: pres.slides.iter().map(|s| s.id).collect() });
    }
    let owner = owners(pres);
    let index = owner.get(at).copied().unwrap_or(pres.sections.len() - 1);
    let moving: Vec<u32> = pres.slides.iter().zip(&owner).skip(at).filter(|(_, o)| **o == index).map(|(s, _)| s.id).collect();
    pres.sections[index].slide_ids.retain(|id| !moving.contains(id));
    let id = new_id(pres, name);
    pres.sections.insert(index + 1, Section { name: name.to_string(), id, slide_ids: moving });
    // A section left empty at the front is dropped when it was the default.
    if pres.sections[index].slide_ids.is_empty() && index == 0 && pres.sections[index].name == "Default Section" {
        pres.sections.remove(index);
        return index;
    }
    index + 1
}

pub fn rename(pres: &mut Presentation, index: usize, name: &str) {
    if let Some(s) = pres.sections.get_mut(index) {
        s.name = name.to_string();
    }
}

/// Remove Section: its slides join the section before (or after, for the
/// first). Removing the last section leaves the deck without sections.
pub fn remove(pres: &mut Presentation, index: usize) {
    normalise(pres);
    if index >= pres.sections.len() {
        return;
    }
    let gone = pres.sections.remove(index);
    if let Some(neighbour) = index.checked_sub(1).or((!pres.sections.is_empty()).then_some(0)) {
        let s = &mut pres.sections[neighbour];
        if neighbour < index {
            s.slide_ids.extend(gone.slide_ids);
        } else {
            let mut ids = gone.slide_ids;
            ids.extend(s.slide_ids.drain(..));
            s.slide_ids = ids;
        }
    }
}

/// Remove Section and its slides.
pub fn remove_with_slides(pres: &mut Presentation, index: usize) {
    normalise(pres);
    let Some(section) = pres.sections.get(index) else { return };
    let ids = section.slide_ids.clone();
    if ids.len() == pres.slides.len() {
        return;
    }
    pres.slides.retain(|s| !ids.contains(&s.id));
    pres.sections.remove(index);
}

/// Move Section Up or Down: the section and its slides swap with the
/// neighbouring section.
pub fn shift(pres: &mut Presentation, index: usize, up: bool) {
    normalise(pres);
    let other = if up { index.checked_sub(1) } else { Some(index + 1) };
    let Some(other) = other.filter(|o| *o < pres.sections.len()) else { return };
    if index >= pres.sections.len() {
        return;
    }
    pres.sections.swap(index, other);
    let order: Vec<u32> = pres.sections.iter().flat_map(|s| s.slide_ids.iter().copied()).collect();
    pres.slides.sort_by_key(|s| order.iter().position(|id| *id == s.id).unwrap_or(usize::MAX));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(n: usize) -> Presentation {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        while pres.slides.len() < n {
            let layout = pres.slides[0].layout;
            let last = pres.slides.len() - 1;
            pres.add_slide(layout, Some(last)).unwrap();
        }
        pres
    }

    #[test]
    fn sections_split_rename_move_and_go() {
        let mut pres = deck(4);
        let ids: Vec<u32> = pres.slides.iter().map(|s| s.id).collect();
        let at = add(&mut pres, 2, "Results");
        assert_eq!(pres.sections.len(), 2);
        assert_eq!(pres.sections[0].name, "Default Section");
        assert_eq!(pres.sections[at].slide_ids, ids[2..].to_vec());
        rename(&mut pres, 0, "Intro");
        shift(&mut pres, 1, true);
        assert_eq!(pres.sections[0].name, "Results");
        assert_eq!(pres.slides[0].id, ids[2]);
        remove(&mut pres, 0);
        assert_eq!(pres.sections.len(), 1);
        assert_eq!(pres.sections[0].slide_ids.len(), 4);
        assert!(pres.sections[0].id.starts_with('{'));
    }
}
