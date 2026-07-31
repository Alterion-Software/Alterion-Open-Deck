//! Video and audio on a slide: the media part, the picture shape that shows
//! its poster frame, and the two relationships PowerPoint expects (the
//! 2006 `video`/`audio` link and the 2010 `media` embed).
//!
//! Trims, fades and bookmarks are not modelled; they are kept when a file
//! carries them, since the shape's XML is kept whole.

use crate::pptx::package::{relative_target, resolve};
use crate::presentation::Presentation;
use crate::shape::{NonVisual, Pic, Shape, ShapeProps, Xfrm};

/// Media endings and their content types.
pub const FORMATS: [(&str, &str); 10] = [
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
    ("wmv", "video/x-ms-wmv"),
    ("avi", "video/x-msvideo"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
];

const VIDEO: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/video";
const AUDIO: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio";
const MEDIA: &str = "http://schemas.microsoft.com/office/2007/relationships/media";

pub fn is_audio(ext: &str) -> bool {
    FORMATS.iter().any(|(e, t)| e.eq_ignore_ascii_case(ext) && t.starts_with("audio"))
}

pub fn is_media(ext: &str) -> bool {
    FORMATS.iter().any(|(e, _)| e.eq_ignore_ascii_case(ext))
}

/// Put a video or audio file on slide `index`, shown by `poster` (PNG
/// bytes) in `xfrm`. Gives the new shape's id.
pub fn insert(pres: &mut Presentation, index: usize, bytes: Vec<u8>, ext: &str, poster: Vec<u8>, xfrm: Xfrm, name: &str) -> Option<u32> {
    let ext = ext.to_ascii_lowercase();
    let audio = is_audio(&ext);
    let part = pres.free_part(&format!("ppt/media/media{{}}.{ext}"));
    pres.package.put(&part, bytes);
    let poster_part = pres.free_part("ppt/media/image{}.png");
    pres.package.put(&poster_part, poster);
    let slide = pres.slide_mut(index)?;
    let target = relative_target(&slide.part, &part);
    let link = slide.rels.add(if audio { AUDIO } else { VIDEO }, target.clone());
    let embed = slide.rels.add(MEDIA, target);
    let image = slide.rels.add(crate::pptx::package::rel_type::IMAGE, relative_target(&slide.part, &poster_part));
    let id = slide.next_shape_id();
    let file = if audio { "a:audioFile" } else { "a:videoFile" };
    let xml = format!(
        r#"<p:pic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:nvPicPr><p:cNvPr id="{id}" name="{name}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr><{file} r:link="{link}"/><p:extLst><p:ext uri="{{DAA4B4D4-6D71-4841-9C94-3DA1A1EBE1C9}}"><p14:media xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" r:embed="{embed}"/></p:ext></p:extLst></p:nvPr></p:nvPicPr></p:pic>"#
    );
    let mut e = crate::xml::parse(xml.as_bytes()).ok()?.root;
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    slide.tree.push(Shape::Pic(Pic {
        nv: NonVisual { id, name: name.to_string(), ..NonVisual::default() },
        props: ShapeProps { xfrm: Some(xfrm), geometry: Some(crate::shape::Geometry::preset("rect")), ..ShapeProps::default() },
        embed: Some(image),
        extras: None,
        xml: Some(e),
    }));
    Some(id)
}

/// The media part a shape on slide `index` plays, if it plays one.
pub fn part_of(pres: &Presentation, index: usize, id: u32) -> Option<String> {
    let slide = pres.slide(index)?;
    let Some(Shape::Pic(pic)) = slide.shape(id) else { return None };
    let nv_pr = pic.xml.as_ref()?.find(&["nvPicPr", "nvPr"])?;
    let file = nv_pr.elements().find(|e| matches!(crate::xml::local(&e.name), "videoFile" | "audioFile" | "quickTimeFile"))?;
    let rel = slide.rels.get(file.attr("r:link")?)?;
    if rel.external {
        return Some(rel.target.clone());
    }
    Some(resolve(&slide.part, &rel.target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_is_inserted_and_found_after_saving() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let id = insert(&mut pres, 0, b"fake video".to_vec(), "MP4", png, Xfrm::new(0, 0, 100, 100), "Video").unwrap();
        let part = part_of(&pres, 0, id).unwrap();
        assert!(part.ends_with(".mp4"), "{part}");
        let back = crate::pptx::read(&crate::pptx::write(&pres, crate::potx::DeckKind::Presentation).unwrap()).unwrap();
        let part = part_of(&back, 0, id).unwrap();
        assert_eq!(back.package.get(&part), Some(&b"fake video"[..]));
        assert!(is_audio("mp3") && !is_audio("mp4"));
    }
}
