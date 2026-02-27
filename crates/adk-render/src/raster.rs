//! Slides as pictures: the SVG from `svg.rs` drawn into pixels, for PNG and
//! JPEG export, the PDF and printing.

use std::sync::Arc;

/// A drawn picture: RGBA pixels, premultiplied as tiny-skia keeps them.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    data: resvg::tiny_skia::Pixmap,
}

fn options() -> usvg::Options<'static> {
    usvg::Options { fontdb: crate::fonts::database(), ..usvg::Options::default() }
}

/// Draw SVG markup at its own pixel size.
pub fn draw(svg: &str) -> Result<Picture, String> {
    let tree = usvg::Tree::from_str(svg, &options()).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("the picture has no size")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
    Ok(Picture { width: size.width(), height: size.height(), data: pixmap })
}

impl Picture {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        self.data.encode_png().map_err(|e| e.to_string())
    }

    /// The pixels as straight (not premultiplied) BGRA, the order gpui's
    /// images keep.
    pub fn bgra(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.width * self.height * 4) as usize);
        for px in self.data.pixels() {
            let c = px.demultiply();
            out.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
        out
    }

    /// The pixels as plain RGB on white, row by row: what a PDF image and a
    /// JPEG want.
    pub fn rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.width * self.height * 3) as usize);
        for px in self.data.pixels() {
            let c = px.demultiply();
            let a = u16::from(c.alpha());
            let blend = |v: u8| ((u16::from(v) * a + 255 * (255 - a)) / 255) as u8;
            out.extend_from_slice(&[blend(c.red()), blend(c.green()), blend(c.blue())]);
        }
        out
    }
}

/// A shared handle so the font database is loaded before a batch starts.
pub fn warm() -> Arc<usvg::fontdb::Database> {
    crate::fonts::database()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_draws_to_pixels() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let (svg, _) = crate::svg::slide(&pres, 0, &crate::svg::Options { width: Some(320.0), ..Default::default() }).unwrap();
        let picture = draw(&svg).unwrap();
        assert_eq!(picture.width, 320);
        assert_eq!(picture.height, 180);
        assert!(picture.png().unwrap().starts_with(b"\x89PNG"));
        assert_eq!(picture.rgb().len(), 320 * 180 * 3);
    }
}
