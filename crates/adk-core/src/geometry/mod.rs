//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! Shape geometry: a preset or custom geometry, worked out for one size into
//! paths to paint and the rectangle text sits in. The evaluator is our own
//! (`formula.rs`); the presets are our own transcription of the standard's
//! formulas (`presets.rs`).

pub mod formula;
pub mod path;
pub mod presets;

use crate::shape::Geometry;
use crate::xml::{Element, local};

pub use formula::FormulaError;
use formula::{builtins, eval, value};
pub use path::{P, Path, Segment};
use path::{Cmd, PathSpec, build};

/// Where text goes, in the shape's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRect {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

/// A geometry worked out for one size.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub paths: Vec<Path>,
    pub text: TextRect,
    /// False when the preset is not one this crate draws yet and the
    /// outline is the rectangle standing in for it.
    pub known: bool,
}

/// A geometry in the form the evaluator takes: presets and custom shapes
/// both come down to this.
struct Spec {
    adjust: Vec<(String, f64)>,
    guides: Vec<(String, String)>,
    paths: Vec<PathSpec>,
    text: Option<[String; 4]>,
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

fn parse_cmds(path: &str) -> Vec<Cmd> {
    path.split(';')
        .filter_map(|cmd| {
            let w = words(cmd);
            let (op, a) = w.split_first()?;
            Some(match (op.as_str(), a) {
                ("M", [x, y]) => Cmd::Move(x.clone(), y.clone()),
                ("L", [x, y]) => Cmd::Line(x.clone(), y.clone()),
                ("A", [wr, hr, st, sw]) => Cmd::Arc(wr.clone(), hr.clone(), st.clone(), sw.clone()),
                ("Z", []) => Cmd::Close,
                _ => panic!("a preset path command this file does not write: {cmd}"),
            })
        })
        .collect()
}

fn preset_spec(preset: &presets::Preset) -> Spec {
    let guides = preset
        .guides
        .split(';')
        .filter_map(|g| {
            let (name, formula) = g.split_once('=')?;
            Some((name.trim().to_string(), formula.trim().to_string()))
        })
        .collect();
    let text = words(preset.text);
    Spec {
        adjust: preset.adjust.iter().map(|(n, v)| (n.to_string(), *v as f64)).collect(),
        guides,
        paths: vec![PathSpec { w: 0.0, h: 0.0, fill: preset.fill, stroke: true, cmds: parse_cmds(preset.path) }],
        text: text.try_into().ok(),
    }
}

fn guide_list(e: Option<&Element>) -> Vec<(String, String)> {
    e.map(|list| {
        list.children_named("gd")
            .filter_map(|gd| Some((gd.attr("name")?.to_string(), gd.attr("fmla")?.to_string())))
            .collect()
    })
    .unwrap_or_default()
}

/// `a:custGeom`, read for its guides and paths.
fn custom_spec(e: &Element) -> Spec {
    let point = |p: &Element| (p.attr("x").unwrap_or("0").to_string(), p.attr("y").unwrap_or("0").to_string());
    let points = |c: &Element| c.children_named("pt").flat_map(|p| <[String; 2]>::from(point(p))).collect::<Vec<_>>();
    let paths = e
        .child("pathLst")
        .map(|list| {
            list.children_named("path")
                .map(|p| PathSpec {
                    w: p.attr_i64("w").unwrap_or(0) as f64,
                    h: p.attr_i64("h").unwrap_or(0) as f64,
                    fill: p.attr("fill") != Some("none"),
                    stroke: p.attr_bool("stroke").unwrap_or(true),
                    cmds: p
                        .elements()
                        .filter_map(|c| match local(&c.name) {
                            "moveTo" => c.child("pt").map(point).map(|(x, y)| Cmd::Move(x, y)),
                            "lnTo" => c.child("pt").map(point).map(|(x, y)| Cmd::Line(x, y)),
                            "arcTo" => {
                                let a = |k: &str| c.attr(k).unwrap_or("0").to_string();
                                Some(Cmd::Arc(a("wR"), a("hR"), a("stAng"), a("swAng")))
                            }
                            "quadBezTo" => points(c).try_into().ok().map(Cmd::Quad),
                            "cubicBezTo" => points(c).try_into().ok().map(Cmd::Cubic),
                            "close" => Some(Cmd::Close),
                            _ => None,
                        })
                        .collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    let text = e.child("rect").map(|r| ["l", "t", "r", "b"].map(|k| r.attr(k).unwrap_or("0").to_string()));
    Spec {
        adjust: guide_list(e.child("avLst"))
            .into_iter()
            .filter_map(|(n, f)| Some((n, f.strip_prefix("val ")?.trim().parse().ok()?)))
            .collect(),
        guides: guide_list(e.child("gdLst")),
        paths,
        text,
    }
}

fn evaluate(spec: &Spec, overrides: &[(String, i64)], w: f64, h: f64) -> Result<(Vec<Path>, TextRect), FormulaError> {
    let mut env = builtins(w, h);
    for (name, default) in &spec.adjust {
        let given = overrides.iter().find(|(n, _)| n == name).map(|(_, v)| *v as f64);
        env.insert(name.clone(), given.unwrap_or(*default));
    }
    for (name, formula) in &spec.guides {
        let v = eval(formula, &env)?;
        env.insert(name.clone(), v);
    }
    let paths = spec.paths.iter().map(|p| build(p, &env, w, h)).collect::<Result<Vec<_>, _>>()?;
    let text = match &spec.text {
        Some([l, t, r, b]) => TextRect { l: value(l, &env)?, t: value(t, &env)?, r: value(r, &env)?, b: value(b, &env)? },
        None => TextRect { l: 0.0, t: 0.0, r: w, b: h },
    };
    Ok((paths, text))
}

/// Work out `geometry` for a shape `w` by `h` (EMUs).
pub fn outline(geometry: &Geometry, w: f64, h: f64) -> Result<Outline, FormulaError> {
    let (spec, overrides, known) = match geometry {
        Geometry::Preset { name, adjust } => match presets::find(name) {
            Some(preset) => (preset_spec(preset), adjust.as_slice(), true),
            None => (preset_spec(&presets::STARTER[0]), &[][..], false),
        },
        Geometry::Custom(e) => (custom_spec(e), &[][..], true),
    };
    let (paths, text) = evaluate(&spec, overrides, w, h)?;
    Ok(Outline { paths, text, known })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f64 = 1_000_000.0;
    const H: f64 = 600_000.0;

    fn draw(name: &str, adjust: &[(&str, i64)]) -> Outline {
        let adjust = adjust.iter().map(|(n, v)| (n.to_string(), *v)).collect();
        outline(&Geometry::Preset { name: name.into(), adjust }, W, H).unwrap()
    }

    fn inside(p: P) -> bool {
        let slack = 1.0;
        p.x >= -slack && p.y >= -slack && p.x <= W + slack && p.y <= H + slack && p.x.is_finite() && p.y.is_finite()
    }

    /// A second value for each adjustable starter shape, away from its default.
    fn other_adjust(preset: &presets::Preset) -> Vec<(&'static str, i64)> {
        preset.adjust.iter().filter(|(n, _)| !matches!(*n, "hf" | "vf")).map(|(n, v)| (*n, v / 2 + 5_000)).collect()
    }

    #[test]
    fn every_starter_shape_draws_inside_its_box_at_two_adjust_values() {
        for preset in &presets::STARTER {
            let first = draw(preset.name, &[]);
            let other = other_adjust(preset);
            let second = draw(preset.name, &other);
            for outline in [&first, &second] {
                assert!(outline.known, "{}", preset.name);
                assert_eq!(outline.paths.len(), 1);
                let path = &outline.paths[0];
                assert!(matches!(path.segments[0], Segment::Move(_)), "{} starts with a move", preset.name);
                assert!(path.segments.len() >= 2, "{}", preset.name);
                assert_eq!(path.fill, preset.name != "line");
                for p in path.points() {
                    assert!(inside(p), "{} goes outside its box at {p:?}", preset.name);
                }
                let t = outline.text;
                assert!(t.l <= t.r && t.t <= t.b, "{} has a text box inside out: {t:?}", preset.name);
                assert!(inside(P { x: t.l, y: t.t }) && inside(P { x: t.r, y: t.b }), "{}", preset.name);
            }
            if !other.is_empty() {
                assert_ne!(first.paths, second.paths, "{} moves with its adjust value", preset.name);
            }
        }
    }

    fn points(o: &Outline) -> Vec<(i64, i64)> {
        o.paths[0].points().map(|p| (p.x.round() as i64, p.y.round() as i64)).collect()
    }

    #[test]
    fn known_corners() {
        assert_eq!(points(&draw("rect", &[])), [(0, 0), (1_000_000, 0), (1_000_000, 600_000), (0, 600_000)]);
        assert_eq!(points(&draw("diamond", &[])), [(0, 300_000), (500_000, 0), (1_000_000, 300_000), (500_000, 600_000)]);
        // The head of a right arrow is as long as half the short side, and
        // its shaft half as tall as the shape.
        assert_eq!(
            points(&draw("rightArrow", &[])),
            [(0, 150_000), (700_000, 150_000), (700_000, 0), (1_000_000, 300_000), (700_000, 600_000), (700_000, 450_000), (0, 450_000)]
        );
        assert_eq!(points(&draw("rightArrow", &[("adj1", 100_000), ("adj2", 0)]))[1], (1_000_000, 0));
        assert_eq!(points(&draw("triangle", &[("adj", 0)]))[1], (0, 0));
        assert_eq!(points(&draw("triangle", &[]))[1], (500_000, 0));
        assert_eq!(points(&draw("chevron", &[]))[1], (700_000, 0));
        assert_eq!(points(&draw("octagon", &[("adj", 50_000)]))[0], (0, 300_000));
    }

    #[test]
    fn adjust_values_are_pinned() {
        // A rounded corner can be no more than half the short side.
        let wide = draw("roundRect", &[("adj", 90_000)]);
        let most = draw("roundRect", &[("adj", 50_000)]);
        assert_eq!(wide.paths, most.paths);
    }

    #[test]
    fn the_star_points_reach_the_box() {
        let star = draw("star5", &[]);
        let ys: Vec<f64> = star.paths[0].points().map(|p| p.y).collect();
        assert!(ys.iter().any(|y| y.abs() < 1.0), "the top point touches the top");
        let max_y = ys.iter().cloned().fold(0.0, f64::max);
        assert!((max_y - H).abs() < H * 0.01, "the lower points reach the bottom: {max_y}");
    }

    #[test]
    fn an_unknown_preset_stands_in_as_a_rectangle() {
        let o = draw("teardrop", &[]);
        assert!(!o.known);
        assert_eq!(points(&o).len(), 4);
    }

    #[test]
    fn a_custom_geometry_is_drawn_from_its_own_guides() {
        let xml = r#"<a:custGeom xmlns:a="a"><a:avLst/><a:gdLst><a:gd name="mid" fmla="*/ w 1 2"/></a:gdLst><a:rect l="l" t="t" r="mid" b="b"/><a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="100" y="0"/></a:lnTo><a:cubicBezTo><a:pt x="100" y="50"/><a:pt x="50" y="100"/><a:pt x="0" y="100"/></a:cubicBezTo><a:close/></a:path><a:path fill="none" stroke="0"><a:moveTo><a:pt x="mid" y="t"/></a:moveTo><a:arcTo wR="wd4" hR="hd4" stAng="0" swAng="cd2"/></a:path></a:pathLst></a:custGeom>"#;
        let e = crate::xml::parse(xml.as_bytes()).unwrap().root;
        let o = outline(&Geometry::Custom(e), W, H).unwrap();
        assert_eq!(o.paths.len(), 2);
        assert_eq!(o.paths[0].segments[1], Segment::Line(P { x: W, y: 0.0 }));
        assert!(matches!(o.paths[0].segments[2], Segment::Cubic(_, _, P { x, y }) if x == 0.0 && y == H));
        assert!(!o.paths[1].fill && !o.paths[1].stroke);
        assert_eq!(o.text.r, W / 2.0);
    }
}
