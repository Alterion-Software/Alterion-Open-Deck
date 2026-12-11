//! Slides as gpui images.
//!
//! `adk-render` writes a slide as SVG and draws it into pixels with the
//! fonts it measured the text with, so what the editor shows is what the
//! PDF and the PNG export show. The pixels are handed to gpui as an image of
//! their own; whoever holds one drops it from the window when it is replaced,
//! or the window's sprite atlas keeps every frame ever drawn.

use std::sync::Arc;

use adk_core::Presentation;
use adk_render::{Options, Placed};
use gpui::RenderImage;

/// Draw slide `index` `width` device pixels wide. `editing` adds the
/// prompts and dashed edges of empty placeholders.
pub fn slide(pres: &Presentation, index: usize, width: f64, editing: bool) -> Option<(Arc<RenderImage>, Vec<Placed>)> {
    slide_without(pres, index, width, editing, Vec::new())
}

/// The editor's slide while a shape with no text yet is typed in: drawn
/// without that shape's prompt, so the caret is not lost in "Click to add
/// title".
pub fn slide_typing(pres: &Presentation, index: usize, width: f64, typing_in: Option<u32>) -> Option<(Arc<RenderImage>, Vec<Placed>)> {
    let opts = Options { width: Some(width.max(8.0)), editing: true, hide_text_of: typing_in, ..Options::default() };
    let (svg, placed) = adk_render::svg::slide(pres, index, &opts)?;
    Some((image_of(&svg)?, placed))
}

/// A slide drawn without some of its shapes (the animated ones, which the
/// show draws on their own).
pub fn slide_without(pres: &Presentation, index: usize, width: f64, editing: bool, hide: Vec<u32>) -> Option<(Arc<RenderImage>, Vec<Placed>)> {
    let opts = Options { width: Some(width.max(8.0)), editing, hide, ..Options::default() };
    let (svg, placed) = adk_render::svg::slide(pres, index, &opts)?;
    Some((image_of(&svg)?, placed))
}

/// SVG markup as a gpui image.
pub fn image_of(svg: &str) -> Option<Arc<RenderImage>> {
    let picture = adk_render::raster::draw(svg).ok()?;
    let buffer = image::RgbaImage::from_raw(picture.width, picture.height, picture.bgra())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// The slide's height for a width, at the deck's proportions.
pub fn height_for(pres: &Presentation, width: f64) -> f64 {
    let (w, h) = (pres.slide_size.cx.0 as f64, pres.slide_size.cy.0 as f64);
    if w <= 0.0 { width * 9.0 / 16.0 } else { width * h / w }
}

/// Thumbnails kept between frames, each with the slide it was drawn from
/// (held, so its address cannot be reused by another slide while the entry
/// lives) and the look of the deck it was drawn in.
#[derive(Default)]
pub struct Thumbnails {
    entries: Vec<Entry>,
    /// Images replaced since the last frame, for the window to drop.
    pub retired: Vec<Arc<RenderImage>>,
}

struct Entry {
    slide: Arc<adk_core::Slide>,
    index: usize,
    width: u32,
    design: u64,
    image: Arc<RenderImage>,
}

/// Something that changes when the deck's look changes without its slides
/// changing: the theme, the slide size.
pub fn design_key(pres: &Presentation) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in &pres.themes {
        t.name.hash(&mut h);
        t.colours.len().hash(&mut h);
        format!("{:?}", t.colours).hash(&mut h);
        t.major_latin.hash(&mut h);
        t.minor_latin.hash(&mut h);
    }
    pres.slide_size.cx.0.hash(&mut h);
    pres.slide_size.cy.0.hash(&mut h);
    h.finish()
}

impl Thumbnails {
    /// Slide `index` at `width` device pixels, drawn once and kept.
    pub fn get(&mut self, pres: &Presentation, index: usize, width: u32) -> Option<Arc<RenderImage>> {
        let slide = pres.slides.get(index)?;
        let design = design_key(pres);
        if let Some(e) = self
            .entries
            .iter()
            .find(|e| Arc::ptr_eq(&e.slide, slide) && e.index == index && e.width == width && e.design == design)
        {
            return Some(e.image.clone());
        }
        let opts = Options { width: Some(f64::from(width)), ..Options::default() };
        let (svg, _) = adk_render::svg::slide(pres, index, &opts)?;
        let image = image_of(&svg)?;
        // The entry this one replaces, if the slide at this place changed.
        if let Some(at) = self.entries.iter().position(|e| e.index == index && e.width == width) {
            let old = self.entries.remove(at);
            self.retired.push(old.image);
        }
        self.entries.push(Entry { slide: slide.clone(), index, width, design, image: image.clone() });
        Some(image)
    }

    /// Forget entries for slides past the end.
    pub fn trim(&mut self, count: usize) {
        let (keep, gone): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries).into_iter().partition(|e| e.index < count);
        self.entries = keep;
        self.retired.extend(gone.into_iter().map(|e| e.image));
    }

    /// Drop the replaced images from the window.
    pub fn sweep(&mut self, window: &mut gpui::Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }
}
