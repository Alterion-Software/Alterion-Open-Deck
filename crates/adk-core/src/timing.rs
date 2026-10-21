//! `p:timing`, the animation tree, as the main sequence of effects the
//! Animations tab edits and the slide show plays.
//!
//! Each effect is an entrance, emphasis, exit or motion path on one shape,
//! started by a click, with the effect before, or after it. An effect with a
//! trigger is not in the click order: it plays when its trigger shape is
//! clicked in the show. The tree is read into that list; it is written back
//! only when the list changed, so a tree with things the list does not hold
//! (sounds, text by paragraph) survives untouched until someone edits the
//! slide's animations.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timing {
    /// Effects in the tree (`p:cTn presetClass`), counted.
    pub effects: usize,
    /// The main sequence, in order.
    pub sequence: Vec<Effect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Entrance,
    Emphasis,
    Exit,
    Path,
}

impl Class {
    pub fn ooxml(self) -> &'static str {
        match self {
            Class::Entrance => "entr",
            Class::Emphasis => "emph",
            Class::Exit => "exit",
            Class::Path => "path",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Class::Entrance => "Entrance",
            Class::Emphasis => "Emphasis",
            Class::Exit => "Exit",
            Class::Path => "Motion Path",
        }
    }

    pub fn from_ooxml(s: &str) -> Option<Self> {
        Some(match s {
            "entr" => Class::Entrance,
            "emph" => Class::Emphasis,
            "exit" => Class::Exit,
            "path" => Class::Path,
            _ => return None,
        })
    }
}

/// The effects the gallery offers, by class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Preset {
    Appear,
    Fade,
    FlyIn,
    Zoom,
    Wipe,
    Pulse,
    GrowShrink,
    Spin,
    Transparency,
    Disappear,
    FadeOut,
    FlyOut,
    ZoomOut,
    /// Along the effect's `motion` points.
    Path,
    /// An emphasis the gallery does not name, by `presetID`; played as none.
    Other(u32),
}

impl Preset {
    pub const ENTRANCE: [Preset; 5] = [Preset::Appear, Preset::Fade, Preset::FlyIn, Preset::Zoom, Preset::Wipe];
    pub const EMPHASIS: [Preset; 4] = [Preset::Pulse, Preset::GrowShrink, Preset::Spin, Preset::Transparency];
    pub const EXIT: [Preset; 4] = [Preset::Disappear, Preset::FadeOut, Preset::FlyOut, Preset::ZoomOut];

    pub fn class(self) -> Class {
        match self {
            Preset::Appear | Preset::Fade | Preset::FlyIn | Preset::Zoom | Preset::Wipe => Class::Entrance,
            Preset::Pulse | Preset::GrowShrink | Preset::Spin | Preset::Transparency | Preset::Other(_) => Class::Emphasis,
            Preset::Disappear | Preset::FadeOut | Preset::FlyOut | Preset::ZoomOut => Class::Exit,
            Preset::Path => Class::Path,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Appear => "Appear",
            Preset::Fade | Preset::FadeOut => "Fade",
            Preset::FlyIn => "Fly In",
            Preset::Zoom | Preset::ZoomOut => "Zoom",
            Preset::Wipe => "Wipe",
            Preset::Pulse => "Pulse",
            Preset::GrowShrink => "Grow/Shrink",
            Preset::Spin => "Spin",
            Preset::Transparency => "Transparency",
            Preset::Disappear => "Disappear",
            Preset::FlyOut => "Fly Out",
            Preset::Path => "Motion Path",
            Preset::Other(_) => "Custom",
        }
    }

    /// `presetID`, as PowerPoint numbers its effects.
    pub fn id(self) -> u32 {
        match self {
            Preset::Appear | Preset::Disappear => 1,
            Preset::FlyIn | Preset::FlyOut => 2,
            Preset::Fade | Preset::FadeOut => 10,
            Preset::Wipe => 22,
            Preset::Zoom | Preset::ZoomOut => 53,
            Preset::Pulse => 26,
            Preset::GrowShrink => 6,
            Preset::Spin => 8,
            Preset::Transparency => 9,
            // A custom path: the points say where it goes.
            Preset::Path => 0,
            Preset::Other(id) => id,
        }
    }

    pub fn from_id(class: Class, id: u32) -> Preset {
        match (class, id) {
            (Class::Entrance, 1) => Preset::Appear,
            (Class::Entrance, 2) => Preset::FlyIn,
            (Class::Entrance, 22) => Preset::Wipe,
            (Class::Entrance, 53) => Preset::Zoom,
            (Class::Entrance, _) => Preset::Fade,
            (Class::Emphasis, 26) => Preset::Pulse,
            (Class::Emphasis, 6) => Preset::GrowShrink,
            (Class::Emphasis, 8) => Preset::Spin,
            (Class::Emphasis, 9) => Preset::Transparency,
            (Class::Emphasis, id) => Preset::Other(id),
            (Class::Exit, 1) => Preset::Disappear,
            (Class::Exit, 2) => Preset::FlyOut,
            (Class::Exit, 53) => Preset::ZoomOut,
            (Class::Exit, _) => Preset::FadeOut,
            (Class::Path, _) => Preset::Path,
        }
    }

    pub fn by_label(class: Class, label: &str) -> Option<Preset> {
        let list: &[Preset] = match class {
            Class::Entrance => &Preset::ENTRANCE,
            Class::Emphasis => &Preset::EMPHASIS,
            Class::Exit => &Preset::EXIT,
            Class::Path => &[Preset::Path],
        };
        list.iter().copied().find(|p| p.label() == label)
    }
}

/// What starts an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Start {
    OnClick,
    WithPrevious,
    AfterPrevious,
}

impl Start {
    pub fn label(self) -> &'static str {
        match self {
            Start::OnClick => "On Click",
            Start::WithPrevious => "With Previous",
            Start::AfterPrevious => "After Previous",
        }
    }
}

/// Where Fly and Wipe come from (or go to): Effect Options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Direction {
    #[default]
    Bottom,
    Left,
    Right,
    Top,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Bottom, Direction::Left, Direction::Right, Direction::Top];

    pub fn label(self) -> &'static str {
        match self {
            Direction::Bottom => "From Bottom",
            Direction::Left => "From Left",
            Direction::Right => "From Right",
            Direction::Top => "From Top",
        }
    }

    /// `presetSubtype` for Fly and Wipe.
    pub fn subtype(self) -> u32 {
        match self {
            Direction::Top => 1,
            Direction::Right => 2,
            Direction::Bottom => 4,
            Direction::Left => 8,
        }
    }

    pub fn from_subtype(n: u32) -> Direction {
        match n {
            1 => Direction::Top,
            2 => Direction::Right,
            8 => Direction::Left,
            _ => Direction::Bottom,
        }
    }

    /// The way off the slide, as (x, y) in shares of its width and height.
    pub fn away(self) -> (f32, f32) {
        match self {
            Direction::Bottom => (0.0, 1.0),
            Direction::Top => (0.0, -1.0),
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
        }
    }
}

/// The motion paths the gallery offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathKind {
    Down,
    Up,
    Left,
    Right,
    Diagonal,
    Arc,
    Circle,
}

impl PathKind {
    pub const ALL: [PathKind; 7] = [PathKind::Down, PathKind::Up, PathKind::Left, PathKind::Right, PathKind::Diagonal, PathKind::Arc, PathKind::Circle];

    pub fn label(self) -> &'static str {
        match self {
            PathKind::Down => "Lines: Down",
            PathKind::Up => "Lines: Up",
            PathKind::Left => "Lines: Left",
            PathKind::Right => "Lines: Right",
            PathKind::Diagonal => "Lines: Diagonal",
            PathKind::Arc => "Arcs",
            PathKind::Circle => "Shapes: Circle",
        }
    }

    pub fn by_label(label: &str) -> Option<PathKind> {
        PathKind::ALL.into_iter().find(|k| k.label() == label)
    }

    /// The path's points from the shape's place, in [`PATH_UNIT`]s of the
    /// slide's width and height.
    pub fn points(self) -> Vec<(i32, i32)> {
        let q = PATH_UNIT / 4;
        match self {
            PathKind::Down => vec![(0, 0), (0, q)],
            PathKind::Up => vec![(0, 0), (0, -q)],
            PathKind::Left => vec![(0, 0), (-q, 0)],
            PathKind::Right => vec![(0, 0), (q, 0)],
            PathKind::Diagonal => vec![(0, 0), (q, q)],
            PathKind::Arc | PathKind::Circle => {
                let (turn, steps) = if self == PathKind::Arc { (std::f64::consts::PI, 12) } else { (std::f64::consts::TAU, 24) };
                let r = f64::from(q) * 0.6;
                (0..=steps)
                    .map(|i| {
                        let a = turn * f64::from(i) / f64::from(steps);
                        // Starts at the shape's place and goes clockwise.
                        ((r * (1.0 - a.cos())) as i32, (r * a.sin()) as i32 * if self == PathKind::Arc { -1 } else { 1 })
                    })
                    .collect()
            }
        }
    }
}

/// Motion path points are kept in hundred-thousandths of the slide.
pub const PATH_UNIT: i32 = 100_000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Effect {
    /// The shape, by `p:cNvPr id`.
    pub shape: u32,
    pub preset: Preset,
    pub start: Start,
    pub duration_ms: u32,
    pub delay_ms: u32,
    /// Effect Options for Fly and Wipe.
    pub direction: Direction,
    /// A motion path's points, from the shape's place, in [`PATH_UNIT`]s of
    /// the slide's width and height. Empty for other effects.
    pub motion: Vec<(i32, i32)>,
    /// Played when this shape is clicked, outside the click order.
    pub trigger: Option<u32>,
}

impl Effect {
    pub fn new(shape: u32, preset: Preset) -> Self {
        let duration_ms = match preset {
            Preset::Appear | Preset::Disappear => 0,
            Preset::Spin | Preset::GrowShrink | Preset::Transparency | Preset::Path => 2000,
            _ => 500,
        };
        Effect { shape, preset, start: Start::OnClick, duration_ms, delay_ms: 0, direction: Direction::Bottom, motion: Vec::new(), trigger: None }
    }

    pub fn path(shape: u32, kind: PathKind) -> Self {
        Effect { motion: kind.points(), ..Effect::new(shape, Preset::Path) }
    }

    /// Whether Effect Options offers a direction.
    pub fn has_direction(&self) -> bool {
        matches!(self.preset, Preset::FlyIn | Preset::FlyOut | Preset::Wipe)
    }

    /// The same effect on another shape, for the Animation Painter. A trigger
    /// on the shape itself stays on it.
    pub fn for_shape(&self, shape: u32) -> Effect {
        let trigger = self.trigger.map(|t| if t == self.shape { shape } else { t });
        Effect { shape, trigger, ..self.clone() }
    }
}

/// The point `p` (0 to 1) of the way along a path, by length.
pub fn along(points: &[(i32, i32)], p: f32) -> (f32, f32) {
    let unit = PATH_UNIT as f32;
    let pts: Vec<(f32, f32)> = points.iter().map(|(x, y)| (*x as f32 / unit, *y as f32 / unit)).collect();
    let Some(first) = pts.first().copied() else { return (0.0, 0.0) };
    let lengths: Vec<f32> = pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).collect();
    let total: f32 = lengths.iter().sum();
    if total <= 0.0 {
        return first;
    }
    let mut left = p.clamp(0.0, 1.0) * total;
    for (i, len) in lengths.iter().enumerate() {
        if left <= *len && *len > 0.0 {
            let t = left / len;
            return (pts[i].0 + (pts[i + 1].0 - pts[i].0) * t, pts[i].1 + (pts[i + 1].1 - pts[i].1) * t);
        }
        left -= len;
    }
    *pts.last().unwrap_or(&first)
}

/// When one effect runs: on which click (0 is the slide coming up, for
/// effects at the front that start with or after the slide), and from and
/// to how many milliseconds after that click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduled {
    pub click: usize,
    pub begin_ms: u32,
    pub end_ms: u32,
}

/// Work out when every effect runs. Gives the schedule, one per effect, and
/// how many clicks the slide takes.
///
/// Effects with a trigger are timed among themselves, per trigger, as if its
/// click were click 1 (every one played by that single click), and take no
/// click of the slide's.
pub fn schedule(sequence: &[Effect]) -> (Vec<Scheduled>, usize) {
    let mut out = vec![Scheduled { click: 0, begin_ms: 0, end_ms: 0 }; sequence.len()];
    let main: Vec<usize> = (0..sequence.len()).filter(|i| sequence[*i].trigger.is_none()).collect();
    let (times, clicks) = schedule_run(main.iter().map(|i| &sequence[*i]), false);
    for (i, t) in main.into_iter().zip(times) {
        out[i] = t;
    }
    let mut triggers: Vec<u32> = sequence.iter().filter_map(|e| e.trigger).collect();
    triggers.sort_unstable();
    triggers.dedup();
    for trigger in triggers {
        let mine: Vec<usize> = (0..sequence.len()).filter(|i| sequence[*i].trigger == Some(trigger)).collect();
        let (times, _) = schedule_run(mine.iter().map(|i| &sequence[*i]), true);
        for (i, t) in mine.into_iter().zip(times) {
            out[i] = t;
        }
    }
    (out, clicks)
}

fn schedule_run<'a>(sequence: impl Iterator<Item = &'a Effect>, one_click: bool) -> (Vec<Scheduled>, usize) {
    let mut out = Vec::new();
    let mut click = 0usize;
    let (mut prev_begin, mut prev_end) = (0u32, 0u32);
    for (n, e) in sequence.enumerate() {
        let start = if one_click && n > 0 && e.start == Start::OnClick { Start::AfterPrevious } else if one_click && n == 0 { Start::OnClick } else { e.start };
        let base = match start {
            Start::OnClick => {
                click += 1;
                prev_end = 0;
                0
            }
            Start::WithPrevious => prev_begin,
            Start::AfterPrevious => prev_end,
        };
        let begin = base + e.delay_ms;
        let end = begin + e.duration_ms;
        out.push(Scheduled { click, begin_ms: begin, end_ms: end });
        prev_begin = begin;
        prev_end = prev_end.max(end);
    }
    (out, click)
}

/// How long click `click` runs, to its last effect's end.
pub fn click_length(sequence: &[Effect], click: usize) -> u32 {
    let (times, _) = schedule(sequence);
    sequence.iter().zip(&times).filter(|(e, s)| e.trigger.is_none() && s.click == click).map(|(_, s)| s.end_ms).max().unwrap_or(0)
}

/// How long a trigger's effects run, from its click.
pub fn trigger_length(sequence: &[Effect], trigger: u32) -> u32 {
    let (times, _) = schedule(sequence);
    sequence.iter().zip(&times).filter(|(e, _)| e.trigger == Some(trigger)).map(|(_, s)| s.end_ms).max().unwrap_or(0)
}

/// How a shape looks at one moment of the show: whether it shows, and its
/// opacity, offset and scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub visible: bool,
    pub opacity: f32,
    /// Offset in shares of the slide's width.
    pub dx: f32,
    /// Offset in shares of the slide's height.
    pub dy: f32,
    pub scale: f32,
    /// Degrees, for Spin.
    pub turn: f32,
}

impl Default for Look {
    fn default() -> Self {
        Look { visible: true, opacity: 1.0, dx: 0.0, dy: 0.0, scale: 1.0, turn: 0.0 }
    }
}

/// The look of `shape` after `click` clicks, `elapsed_ms` into the last,
/// with no trigger clicked.
pub fn look_of(sequence: &[Effect], shape: u32, click: usize, elapsed_ms: u32) -> Look {
    look_at(sequence, shape, click, elapsed_ms, &[])
}

/// The look of `shape` after `click` clicks, `elapsed_ms` into the last,
/// with the triggers in `fired` clicked that many milliseconds ago.
pub fn look_at(sequence: &[Effect], shape: u32, click: usize, elapsed_ms: u32, fired: &[(u32, u32)]) -> Look {
    let (times, _) = schedule(sequence);
    let mine: Vec<(&Effect, &Scheduled)> = sequence.iter().zip(&times).filter(|(e, _)| e.shape == shape).collect();
    let mut look = Look::default();
    // Hidden at first when its first effect is an entrance.
    if mine.first().is_some_and(|(e, _)| e.preset.class() == Class::Entrance) {
        look.visible = false;
    }
    // Moved along the paths already run, then the one running.
    let (mut px, mut py) = (0.0f32, 0.0f32);
    for (e, t) in mine {
        // A triggered effect counts from its trigger's click, as click 1.
        let (click, elapsed_ms) = match e.trigger {
            None => (click, elapsed_ms),
            Some(trigger) => match fired.iter().find(|(id, _)| *id == trigger) {
                Some((_, ms)) => (1, *ms),
                None => continue,
            },
        };
        let started = t.click < click || (t.click == click && elapsed_ms >= t.begin_ms);
        if !started {
            continue;
        }
        let p = if t.click < click || t.end_ms <= t.begin_ms || elapsed_ms >= t.end_ms {
            1.0
        } else {
            (elapsed_ms - t.begin_ms) as f32 / (t.end_ms - t.begin_ms) as f32
        };
        let ease = 1.0 - (1.0 - p) * (1.0 - p);
        let (ax, ay) = e.direction.away();
        match e.preset {
            Preset::Appear => look = Look::default(),
            Preset::Fade | Preset::Wipe => look = Look { opacity: p, ..Look::default() },
            Preset::FlyIn => look = Look { dx: ax * (1.0 - ease), dy: ay * (1.0 - ease), ..Look::default() },
            Preset::Zoom => look = Look { opacity: p, scale: ease.max(0.01), ..Look::default() },
            Preset::Pulse => look.scale = 1.0 + 0.1 * (std::f32::consts::PI * p).sin(),
            Preset::GrowShrink => look.scale = 1.0 + 0.5 * ease,
            Preset::Spin => look.turn = 360.0 * ease,
            Preset::Transparency => look.opacity = 1.0 - 0.5 * ease,
            Preset::Disappear => look.visible = false,
            Preset::FadeOut => {
                look.opacity = 1.0 - p;
                look.visible = p < 1.0;
            }
            Preset::FlyOut => {
                look.dx = ax * ease;
                look.dy = ay * ease;
                look.visible = p < 1.0;
            }
            Preset::Path => {
                let smooth = p * p * (3.0 - 2.0 * p);
                let (x, y) = along(&e.motion, smooth);
                let (x0, y0) = along(&e.motion, 0.0);
                look.dx = px + x - x0;
                look.dy = py + y - y0;
                if p >= 1.0 {
                    (px, py) = (look.dx, look.dy);
                }
            }
            Preset::ZoomOut => {
                look.scale = (1.0 - ease).max(0.01);
                look.opacity = 1.0 - p;
                look.visible = p < 1.0;
            }
            Preset::Other(_) => {}
        }
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_and_offsets_follow_the_starts() {
        let mut seq = vec![Effect::new(2, Preset::Fade), Effect::new(3, Preset::FlyIn), Effect::new(4, Preset::Zoom)];
        seq[1].start = Start::WithPrevious;
        seq[2].start = Start::AfterPrevious;
        let (times, clicks) = schedule(&seq);
        assert_eq!(clicks, 1);
        assert_eq!((times[0].click, times[0].begin_ms), (1, 0));
        assert_eq!((times[1].click, times[1].begin_ms), (1, 0));
        assert_eq!((times[2].click, times[2].begin_ms), (1, 500));
        assert_eq!(click_length(&seq, 1), 1000);
        // An effect that starts with the slide plays at click 0.
        let mut front = vec![Effect::new(2, Preset::Fade)];
        front[0].start = Start::AfterPrevious;
        assert_eq!(schedule(&front).0[0].click, 0);
    }

    #[test]
    fn paths_directions_and_triggers_play() {
        let mut fly = Effect::new(2, Preset::FlyIn);
        fly.direction = Direction::Left;
        let seq = vec![fly, Effect::path(3, PathKind::Right)];
        let start = look_of(&seq, 2, 1, 0);
        assert!(start.dx < -0.99 && start.dy.abs() < 0.001);
        // The path plays on the second click and ends a quarter across.
        let end = look_of(&seq, 3, 2, 5000);
        assert!((end.dx - 0.25).abs() < 0.001, "{end:?}");
        let half = look_of(&seq, 3, 2, 1000);
        assert!(half.dx > 0.1 && half.dx < 0.15, "{half:?}");

        let mut shown = Effect::new(4, Preset::Fade);
        shown.trigger = Some(9);
        let seq = vec![Effect::new(2, Preset::Fade), shown];
        // The triggered effect takes no click and waits for its trigger.
        assert_eq!(schedule(&seq).1, 1);
        assert!(!look_at(&seq, 4, 1, 5000, &[]).visible);
        assert!(look_at(&seq, 4, 0, 0, &[(9, 600)]).opacity > 0.99);
        assert_eq!(trigger_length(&seq, 9), 500);
        let circle = PathKind::Circle.points();
        assert_eq!(circle.first(), Some(&(0, 0)));
        let back = circle.last().unwrap();
        assert!(back.0.abs() < 10 && back.1.abs() < 10);
    }

    #[test]
    fn an_entrance_hides_the_shape_until_it_plays() {
        let seq = vec![Effect::new(2, Preset::Fade), Effect::new(2, Preset::FadeOut)];
        assert!(!look_of(&seq, 2, 0, 0).visible);
        let half = look_of(&seq, 2, 1, 250);
        assert!(half.visible && (half.opacity - 0.5).abs() < 0.01);
        assert!(look_of(&seq, 2, 1, 600).opacity > 0.99);
        assert!(!look_of(&seq, 2, 2, 600).visible);
        assert!(look_of(&seq, 9, 0, 0).visible);
    }
}
