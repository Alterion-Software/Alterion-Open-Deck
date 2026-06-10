//! `p:timing`, the animation tree, as the main sequence of effects the
//! Animations tab edits and the slide show plays.
//!
//! Each effect is an entrance, emphasis or exit on one shape, started by a
//! click, with the effect before, or after it. The tree is read into that
//! list; it is written back only when the list changed, so a tree with
//! things the list does not hold (triggers, motion paths, sounds) survives
//! untouched until someone edits the slide's animations.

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
}

impl Class {
    pub fn ooxml(self) -> &'static str {
        match self {
            Class::Entrance => "entr",
            Class::Emphasis => "emph",
            Class::Exit => "exit",
        }
    }

    pub fn from_ooxml(s: &str) -> Option<Self> {
        Some(match s {
            "entr" => Class::Entrance,
            "emph" => Class::Emphasis,
            "exit" => Class::Exit,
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
        }
    }

    pub fn by_label(class: Class, label: &str) -> Option<Preset> {
        let list: &[Preset] = match class {
            Class::Entrance => &Preset::ENTRANCE,
            Class::Emphasis => &Preset::EMPHASIS,
            Class::Exit => &Preset::EXIT,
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Effect {
    /// The shape, by `p:cNvPr id`.
    pub shape: u32,
    pub preset: Preset,
    pub start: Start,
    pub duration_ms: u32,
    pub delay_ms: u32,
}

impl Effect {
    pub fn new(shape: u32, preset: Preset) -> Self {
        let duration_ms = match preset {
            Preset::Appear | Preset::Disappear => 0,
            Preset::Spin | Preset::GrowShrink | Preset::Transparency => 2000,
            _ => 500,
        };
        Effect { shape, preset, start: Start::OnClick, duration_ms, delay_ms: 0 }
    }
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
pub fn schedule(sequence: &[Effect]) -> (Vec<Scheduled>, usize) {
    let mut out = Vec::with_capacity(sequence.len());
    let mut click = 0usize;
    let (mut prev_begin, mut prev_end) = (0u32, 0u32);
    for e in sequence {
        let base = match e.start {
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
    schedule(sequence).0.iter().filter(|s| s.click == click).map(|s| s.end_ms).max().unwrap_or(0)
}

/// How a shape looks at one moment of the show: whether it shows, and its
/// opacity, offset (shares of the slide's height) and scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub visible: bool,
    pub opacity: f32,
    pub dx: f32,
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

/// The look of `shape` after `click` clicks, `elapsed_ms` into the last.
pub fn look_of(sequence: &[Effect], shape: u32, click: usize, elapsed_ms: u32) -> Look {
    let (times, _) = schedule(sequence);
    let mine: Vec<(&Effect, &Scheduled)> = sequence.iter().zip(&times).filter(|(e, _)| e.shape == shape).collect();
    let mut look = Look::default();
    // Hidden at first when its first effect is an entrance.
    if mine.first().is_some_and(|(e, _)| e.preset.class() == Class::Entrance) {
        look.visible = false;
    }
    for (e, t) in mine {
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
        match e.preset {
            Preset::Appear => look = Look::default(),
            Preset::Fade | Preset::Wipe => look = Look { opacity: p, ..Look::default() },
            Preset::FlyIn => look = Look { dy: 1.0 - ease, ..Look::default() },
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
                look.dy = ease;
                look.visible = p < 1.0;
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
