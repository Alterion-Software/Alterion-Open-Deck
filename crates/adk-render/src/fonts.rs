//! The machine's fonts: which face a typeface name comes out as, and how wide
//! its characters are.
//!
//! Text in a slide is laid out here, not by whatever draws it, so a line
//! breaks in the same place on the canvas, in a thumbnail, in the PDF and in
//! an exported picture. The measurements come from the font files themselves
//! (their advance widths), read once per face and kept.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use usvg::fontdb::{Database, Family, ID, Query, Stretch, Style, Weight};

/// The font database every renderer here shares: the machine's fonts, read
/// once, on first use.
pub fn database() -> Arc<Database> {
    static DB: OnceLock<Arc<Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Database::new();
        #[cfg(not(target_family = "wasm"))]
        db.load_system_fonts();
        for (data, _) in EXTRA.lock().map(|e| e.clone()).unwrap_or_default() {
            db.load_font_data(data);
        }
        // What `sans-serif` and the rest mean when a typeface is missing.
        for (generic, choices) in [
            ("sans", ["Liberation Sans", "Arimo", "DejaVu Sans", "Noto Sans", "Inter", "Inter Variable", "Arial"]),
            ("serif", ["Liberation Serif", "Tinos", "DejaVu Serif", "Noto Serif", "Times New Roman", "Georgia", "Inter Variable"]),
            ("mono", ["Liberation Mono", "Cousine", "DejaVu Sans Mono", "Noto Sans Mono", "Courier New", "Consolas", "Inter Variable"]),
        ] {
            if let Some(name) = choices.iter().find(|name| has_family(&db, name)) {
                match generic {
                    "sans" => db.set_sans_serif_family(*name),
                    "serif" => db.set_serif_family(*name),
                    _ => db.set_monospace_family(*name),
                }
            }
        }
        Arc::new(db)
    })
    .clone()
}

/// Fonts handed in before the database is first used, for a build with no
/// system fonts to read (the browser).
static EXTRA: Mutex<Vec<(Vec<u8>, ())>> = Mutex::new(Vec::new());

/// Add a font from bytes. Only fonts added before the first measurement or
/// render are seen.
pub fn add_font(data: Vec<u8>) {
    if let Ok(mut extra) = EXTRA.lock() {
        extra.push((data, ()));
    }
}

fn has_family(db: &Database, name: &str) -> bool {
    db.faces().any(|face| face.families.iter().any(|(family, _)| family.eq_ignore_ascii_case(name)))
}

/// Typefaces Office decks name that are rarely installed, and the free
/// faces that stand in for them: metric compatible where one exists.
const SUBSTITUTES: [(&str, &[&str]); 16] = [
    ("Calibri", &["Carlito", "Liberation Sans"]),
    ("Calibri Light", &["Carlito", "Liberation Sans"]),
    ("Cambria", &["Caladea", "Liberation Serif"]),
    ("Arial", &["Liberation Sans", "Arimo"]),
    ("Helvetica", &["Liberation Sans", "Arimo"]),
    ("Arial Narrow", &["Liberation Sans Narrow", "Liberation Sans"]),
    ("Times New Roman", &["Liberation Serif", "Tinos"]),
    ("Times", &["Liberation Serif", "Tinos"]),
    ("Courier New", &["Liberation Mono", "Cousine"]),
    ("Courier", &["Liberation Mono", "Cousine"]),
    ("Georgia", &["Gelasio", "Liberation Serif"]),
    ("Segoe UI", &["Noto Sans", "Liberation Sans"]),
    ("Aptos", &["Inter", "Noto Sans", "Liberation Sans"]),
    ("Verdana", &["DejaVu Sans", "Open Sans"]),
    ("Tahoma", &["DejaVu Sans", "Noto Sans"]),
    ("Consolas", &["Inconsolata", "Liberation Mono"]),
];

/// Whether a typeface reads as a serif face, for choosing a stand-in.
fn looks_serif(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["serif", "times", "roman", "georgia", "garamond", "cambria", "book", "palatino", "baskerville"]
        .iter()
        .any(|hint| lower.contains(hint))
        && !lower.contains("sans")
}

fn looks_mono(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["mono", "courier", "consol", "code"].iter().any(|hint| lower.contains(hint))
}

/// The family a typeface comes out as on this machine: itself when it is
/// installed, else a stand-in. Remembered, since a deck asks for the same
/// few faces thousands of times.
pub fn family(name: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(name).cloned()) {
        return found;
    }
    let db = database();
    let found = if has_family(&db, name) {
        name.to_string()
    } else {
        let listed = SUBSTITUTES
            .iter()
            .find(|(asked, _)| asked.eq_ignore_ascii_case(name))
            .and_then(|(_, choices)| choices.iter().find(|choice| has_family(&db, choice)));
        match listed {
            Some(choice) => choice.to_string(),
            None => {
                let generic = if looks_mono(name) {
                    Family::Monospace
                } else if looks_serif(name) {
                    Family::Serif
                } else {
                    Family::SansSerif
                };
                db.family_name(&generic).to_string()
            }
        }
    };
    if let Ok(mut c) = cache.lock() {
        c.insert(name.to_string(), found.clone());
    }
    found
}

/// One face's widths, as a share of the em, and its vertical metrics.
#[derive(Debug, Clone)]
pub struct Metrics {
    advances: HashMap<char, f32>,
    /// What a character not in the table is taken to be.
    average: f32,
    pub ascent: f32,
    pub descent: f32,
}

impl Metrics {
    /// A stand-in when no face could be found: Helvetica-like proportions.
    fn guessed() -> Self {
        Metrics { advances: HashMap::new(), average: 0.52, ascent: 0.9, descent: 0.22 }
    }

    pub fn advance(&self, ch: char) -> f32 {
        match ch {
            ' ' => self.advances.get(&' ').copied().unwrap_or(0.28),
            '\t' => self.advances.get(&' ').copied().unwrap_or(0.28) * 4.0,
            _ => self.advances.get(&ch).copied().unwrap_or_else(|| {
                if ch.is_ascii_uppercase() || ('\u{4e00}'..='\u{9fff}').contains(&ch) {
                    self.average * 1.3
                } else {
                    self.average
                }
            }),
        }
    }

    /// The width of `text` at `size` (any unit; the result is in the same).
    pub fn width(&self, text: &str, size: f64) -> f64 {
        text.chars().map(|ch| f64::from(self.advance(ch))).sum::<f64>() * size
    }
}

fn face_id(db: &Database, family: &str, bold: bool, italic: bool) -> Option<ID> {
    let families = [Family::Name(family), Family::SansSerif];
    db.query(&Query {
        families: &families,
        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
        stretch: Stretch::Normal,
        style: if italic { Style::Italic } else { Style::Normal },
    })
}

/// The metrics of a face, read the first time it is asked for.
pub fn metrics(family: &str, bold: bool, italic: bool) -> Arc<Metrics> {
    type Key = (String, bool, bool);
    static CACHE: OnceLock<Mutex<HashMap<Key, Arc<Metrics>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (family.to_string(), bold, italic);
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let db = database();
    let read = face_id(&db, family, bold, italic).and_then(|id| {
        db.with_face_data(id, |data, index| {
            let face = ttf_parser::Face::parse(data, index).ok()?;
            let em = f32::from(face.units_per_em());
            let mut advances = HashMap::new();
            let ranges = [(0x20u32, 0x250u32), (0x2000, 0x2070), (0x20A0, 0x20C0), (0x2100, 0x2200), (0x25A0, 0x2700)];
            let mut total = 0.0;
            let mut count = 0.0;
            for (from, to) in ranges {
                for code in from..to {
                    let Some(ch) = char::from_u32(code) else { continue };
                    if let Some(glyph) = face.glyph_index(ch)
                        && let Some(advance) = face.glyph_hor_advance(glyph)
                    {
                        let share = f32::from(advance) / em;
                        if ch.is_ascii_lowercase() {
                            total += share;
                            count += 1.0;
                        }
                        advances.insert(ch, share);
                    }
                }
            }
            Some(Metrics {
                advances,
                average: if count > 0.0 { total / count } else { 0.52 },
                ascent: f32::from(face.ascender()) / em,
                descent: -f32::from(face.descender()) / em,
            })
        })
        .flatten()
    });
    let found = Arc::new(read.unwrap_or_else(Metrics::guessed));
    if let Ok(mut c) = cache.lock() {
        c.insert(key, found.clone());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wider_text_measures_wider() {
        let m = metrics(&family("Liberation Sans"), false, false);
        assert!(m.width("WWWW", 10.0) > m.width("iiii", 10.0));
        assert!(m.width("abc", 20.0) > m.width("abc", 10.0));
        assert!(m.ascent > 0.0);
    }

    #[test]
    fn a_missing_face_gets_a_stand_in() {
        let name = family("A Typeface Nobody Has 1234");
        assert!(!name.is_empty());
        assert_ne!(name, "A Typeface Nobody Has 1234");
    }
}
