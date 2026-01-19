//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! Shape paths, worked out: the commands of a preset or custom geometry with
//! every guide replaced by its value, and arcs turned into cubic curves, so
//! a painter needs only move, line, cubic and close.

use super::formula::{Env, FormulaError, radians, value};

/// A point in the shape's own space: EMUs from its top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Move(P),
    Line(P),
    Cubic(P, P, P),
    Close,
}

/// One drawing command, with its arguments still guide names or numbers.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Move(String, String),
    Line(String, String),
    /// Width radius, height radius, start angle, swing angle.
    Arc(String, String, String, String),
    Quad([String; 4]),
    Cubic([String; 6]),
    Close,
}

/// A path as the geometry describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct PathSpec {
    /// The path's own coordinate space; zero means the shape's.
    pub w: f64,
    pub h: f64,
    pub fill: bool,
    pub stroke: bool,
    pub cmds: Vec<Cmd>,
}

/// A path ready to paint.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub fill: bool,
    pub stroke: bool,
    pub segments: Vec<Segment>,
}

impl Path {
    /// Every point the path passes through or pulls towards.
    pub fn points(&self) -> impl Iterator<Item = P> + '_ {
        self.segments.iter().flat_map(|s| match *s {
            Segment::Move(p) | Segment::Line(p) => vec![p],
            Segment::Cubic(a, b, c) => vec![a, b, c],
            Segment::Close => Vec::new(),
        })
    }
}

/// The parametric angle of the point at visual angle `theta` on an
/// ellipse of radii `wr`, `hr`. DrawingML gives arc angles as the angle a
/// line from the centre makes, which is not the parameter of the point.
fn parametric(theta: f64, wr: f64, hr: f64) -> f64 {
    (wr * theta.sin()).atan2(hr * theta.cos())
}

/// An elliptical arc from `from` as cubic curves of at most a quarter turn.
fn arc(from: P, wr: f64, hr: f64, start: f64, swing: f64, out: &mut Vec<Segment>) -> P {
    let t0 = parametric(radians(start), wr, hr);
    let mut t1 = parametric(radians(start + swing), wr, hr);
    // Keep the turn the same way round and the same size as asked.
    let whole = std::f64::consts::TAU;
    if swing > 0.0 {
        while t1 <= t0 {
            t1 += whole;
        }
        if radians(swing) >= whole {
            t1 = t0 + whole;
        }
    } else if swing < 0.0 {
        while t1 >= t0 {
            t1 -= whole;
        }
        if radians(-swing) >= whole {
            t1 = t0 - whole;
        }
    } else {
        return from;
    }
    let centre = P { x: from.x - wr * t0.cos(), y: from.y - hr * t0.sin() };
    let at = |t: f64| P { x: centre.x + wr * t.cos(), y: centre.y + hr * t.sin() };
    let pieces = ((t1 - t0).abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
    let step = (t1 - t0) / pieces as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let mut t = t0;
    let mut end = from;
    for _ in 0..pieces {
        let next = t + step;
        let (a, b) = (at(t), at(next));
        let c1 = P { x: a.x - k * wr * t.sin(), y: a.y + k * hr * t.cos() };
        let c2 = P { x: b.x + k * wr * next.sin(), y: b.y - k * hr * next.cos() };
        out.push(Segment::Cubic(c1, c2, b));
        end = b;
        t = next;
    }
    end
}

/// Work out a path for a shape `w` by `h` whose guides are in `env`.
pub fn build(spec: &PathSpec, env: &Env, w: f64, h: f64) -> Result<Path, FormulaError> {
    let sx = if spec.w > 0.0 { w / spec.w } else { 1.0 };
    let sy = if spec.h > 0.0 { h / spec.h } else { 1.0 };
    let v = |a: &str| value(a, env);
    let pt = |x: &str, y: &str| -> Result<P, FormulaError> { Ok(P { x: v(x)? * sx, y: v(y)? * sy }) };
    let mut segments = Vec::new();
    let mut current = P { x: 0.0, y: 0.0 };
    let mut start = current;
    for cmd in &spec.cmds {
        match cmd {
            Cmd::Move(x, y) => {
                current = pt(x, y)?;
                start = current;
                segments.push(Segment::Move(current));
            }
            Cmd::Line(x, y) => {
                current = pt(x, y)?;
                segments.push(Segment::Line(current));
            }
            Cmd::Arc(wr, hr, st, sw) => {
                current = arc(current, v(wr)? * sx, v(hr)? * sy, v(st)?, v(sw)?, &mut segments);
            }
            Cmd::Quad([x1, y1, x2, y2]) => {
                let (c, end) = (pt(x1, y1)?, pt(x2, y2)?);
                let c1 = P { x: current.x + 2.0 / 3.0 * (c.x - current.x), y: current.y + 2.0 / 3.0 * (c.y - current.y) };
                let c2 = P { x: end.x + 2.0 / 3.0 * (c.x - end.x), y: end.y + 2.0 / 3.0 * (c.y - end.y) };
                segments.push(Segment::Cubic(c1, c2, end));
                current = end;
            }
            Cmd::Cubic([x1, y1, x2, y2, x3, y3]) => {
                let (c1, c2, end) = (pt(x1, y1)?, pt(x2, y2)?, pt(x3, y3)?);
                segments.push(Segment::Cubic(c1, c2, end));
                current = end;
            }
            Cmd::Close => {
                segments.push(Segment::Close);
                current = start;
            }
        }
    }
    Ok(Path { fill: spec.fill, stroke: spec.stroke, segments })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::formula::builtins;

    fn s(a: &str) -> String {
        a.to_string()
    }

    #[test]
    fn a_quarter_arc_ends_on_the_ellipse() {
        // From the left middle of a 200 by 100 ellipse, a quarter turn
        // clockwise from 180 degrees ends at the top middle.
        let env = builtins(200.0, 100.0);
        let spec = PathSpec {
            w: 0.0,
            h: 0.0,
            fill: true,
            stroke: true,
            cmds: vec![Cmd::Move(s("l"), s("vc")), Cmd::Arc(s("wd2"), s("hd2"), s("cd2"), s("cd4"))],
        };
        let path = build(&spec, &env, 200.0, 100.0).unwrap();
        let Segment::Cubic(_, _, end) = path.segments[1] else { panic!("an arc is a curve") };
        assert!((end.x - 100.0).abs() < 1e-6 && end.y.abs() < 1e-6, "{end:?}");
    }

    #[test]
    fn a_whole_turn_is_four_curves_back_to_the_start() {
        let env = builtins(100.0, 100.0);
        let spec = PathSpec {
            w: 0.0,
            h: 0.0,
            fill: true,
            stroke: true,
            cmds: vec![Cmd::Move(s("r"), s("vc")), Cmd::Arc(s("wd2"), s("hd2"), s("0"), s("21600000"))],
        };
        let path = build(&spec, &env, 100.0, 100.0).unwrap();
        assert_eq!(path.segments.len(), 5);
        let Segment::Cubic(_, _, end) = path.segments[4] else { panic!() };
        assert!((end.x - 100.0).abs() < 1e-6 && (end.y - 50.0).abs() < 1e-6);
    }

    #[test]
    fn a_path_with_its_own_space_is_scaled_to_the_shape() {
        let env = builtins(500.0, 300.0);
        let spec = PathSpec { w: 10.0, h: 10.0, fill: true, stroke: true, cmds: vec![Cmd::Move(s("10"), s("5"))] };
        let path = build(&spec, &env, 500.0, 300.0).unwrap();
        assert_eq!(path.segments[0], Segment::Move(P { x: 500.0, y: 150.0 }));
    }
}
