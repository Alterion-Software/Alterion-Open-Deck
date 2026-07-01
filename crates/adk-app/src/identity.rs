//! Who this application is, for the shell: Alterion Open Deck.
//!
//! The launcher binary reads this same file (`adk-launcher` includes it by
//! path), so the editor and its splash cannot disagree about the name, the
//! version or the colour.

use alterion_shell::identity::{AppIdentity, DocumentType, LauncherArt};
use alterion_shell::launcher::{ACCENT_BRIGHT, INK, INK_FAINT, LINE, PAPER, colour, paint_rect};
use gpui::Window;

/// Open Deck, as the shell knows it.
pub static IDENTITY: AppIdentity = AppIdentity {
    name: "Alterion Open Deck",
    short: "Open Deck",
    slug: "alterion-open-deck",
    env_prefix: "ADK",
    url_scheme: "adk",
    registry_key: r"Software\Alterion\Open Deck",
    gitlab_path: "alterion-software/alterion-open-deck",
    // The numeric id of alterion-software/alterion-open-deck, once the
    // project exists on GitLab. While this is `None` every update check
    // answers "off" and no request is made at all.
    gitlab_project_id: None,
    gitlab_by_path: false,
    github_mirror: None,
    documents: &[
        DocumentType {
            ext: "pptx",
            label: "PowerPoint presentation",
            mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            opens: true,
            saves: true,
        },
        DocumentType {
            ext: "potx",
            label: "PowerPoint template",
            mime: "application/vnd.openxmlformats-officedocument.presentationml.template",
            opens: true,
            saves: true,
        },
        DocumentType {
            ext: "ppsx",
            label: "PowerPoint show",
            mime: "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            opens: true,
            saves: true,
        },
        DocumentType {
            ext: "odp",
            label: "OpenDocument presentation",
            mime: "application/vnd.oasis.opendocument.presentation",
            opens: true,
            saves: true,
        },
        DocumentType {
            ext: "ppt",
            label: "PowerPoint 97-2003 presentation",
            mime: "application/vnd.ms-powerpoint",
            opens: true,
            saves: false,
        },
    ],
    accent: ACCENT,
    launcher_art: LauncherArt { native: (320.0, 260.0), paint: paint_art },
    welcome: "Alterion Open Deck is free, and every part of it stays free. Nothing is locked \
              behind a payment, nothing is limited or slowed down, and there is nothing to buy. \
              If it has been useful and you would like to help it keep being built, the ways to \
              do that are below.",
    version: env!("CARGO_PKG_VERSION"),
    changelog: include_str!("../../../CHANGELOG.md"),
};

/// The accent: a warm coral, the slide title bar in the drawing.
const ACCENT: u32 = 0xd98a6c;

/// The presentation art, scaled to `scale` of its native 320 x 260: a slide
/// with a title, a few bullet lines and a chart, with the next slide behind
/// it and a strip of thumbnails down the side.
pub fn paint_art(origin_x: f32, origin_y: f32, scale: f32, window: &mut Window) {
    let origin = (origin_x, origin_y);
    // The thumbnail strip.
    for i in 0..4 {
        let y = 34.0 + i as f32 * 46.0;
        let tone = if i == 1 { colour(ACCENT, 0.9) } else { colour(LINE, 1.0) };
        paint_rect(origin, scale, (12.0, y, 56.0, 34.0), 2.0, colour(PAPER, 0.8), Some(tone), window);
        paint_rect(origin, scale, (18.0, y + 6.0, 30.0, 4.0), 1.0, colour(INK_FAINT, 0.7), None, window);
    }
    // The slide behind.
    paint_rect(origin, scale, (96.0, 26.0, 212.0, 128.0), 4.0, colour(PAPER, 0.55), Some(colour(LINE, 0.8)), window);
    // The slide itself, 16:9.
    let (sx, sy, sw, sh) = (84.0, 48.0, 220.0, 124.0);
    paint_rect(origin, scale, (sx, sy, sw, sh), 4.0, colour(PAPER, 1.0), Some(colour(LINE, 1.0)), window);
    // Its title.
    paint_rect(origin, scale, (sx + 16.0, sy + 16.0, 120.0, 10.0), 2.0, colour(ACCENT, 1.0), None, window);
    // Bullet lines.
    for (i, w) in [86.0, 70.0, 92.0, 54.0].iter().enumerate() {
        let y = sy + 42.0 + i as f32 * 16.0;
        paint_rect(origin, scale, (sx + 18.0, y, 5.0, 5.0), 2.5, colour(ACCENT_BRIGHT, 0.9), None, window);
        paint_rect(origin, scale, (sx + 30.0, y + 1.0, *w, 3.5), 1.0, colour(INK, 0.25), None, window);
    }
    // A small bar chart at the right.
    for (i, h) in [28.0, 44.0, 36.0, 56.0].iter().enumerate() {
        let x = sx + 142.0 + i as f32 * 16.0;
        let tone = if i == 3 { colour(ACCENT, 1.0) } else { colour(INK_FAINT, 0.55) };
        paint_rect(origin, scale, (x, sy + sh - 16.0 - h, 10.0, *h), 1.0, tone, None, window);
    }
    paint_rect(origin, scale, (sx + 136.0, sy + sh - 16.0, 72.0, 1.0), 0.0, colour(LINE, 1.0), None, window);
    // The notes pane under it.
    paint_rect(origin, scale, (sx, sy + sh + 14.0, sw, 30.0), 3.0, colour(PAPER, 0.7), Some(colour(LINE, 0.9)), window);
    paint_rect(origin, scale, (sx + 10.0, sy + sh + 24.0, 110.0, 3.0), 1.0, colour(INK_FAINT, 0.6), None, window);
    paint_rect(origin, scale, (sx + 10.0, sy + sh + 32.0, 80.0, 3.0), 1.0, colour(INK_FAINT, 0.45), None, window);
}
