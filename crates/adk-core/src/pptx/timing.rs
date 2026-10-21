//! `p:timing`: the main sequence and the trigger sequences read into
//! effects, and written back as the tree PowerPoint makes when the effects
//! changed.

use crate::timing::{Class, Direction, Effect, PATH_UNIT, Preset, Scheduled, Start, Timing};
use crate::xml::{Element, Node};

pub fn read(slide: &Element) -> Option<Timing> {
    let timing = slide.child("timing")?;
    let mut sequence = Vec::new();
    if let Some(main) = find(timing, &|e| e.is("cTn") && e.attr("nodeType") == Some("mainSeq")) {
        collect(main, None, &mut sequence);
    }
    let mut interactive = Vec::new();
    find_all(timing, &|e| e.is("cTn") && e.attr("nodeType") == Some("interactiveSeq"), &mut interactive);
    for seq in interactive {
        let trigger = seq
            .child("stCondLst")
            .and_then(|l| l.children_named("cond").find(|c| c.attr("evt") == Some("onClick")))
            .and_then(|c| find(c, &|x| x.is("spTgt")))
            .and_then(|t| t.attr_i64("spid"))
            .map(|id| id as u32);
        if let Some(trigger) = trigger {
            collect(seq, Some(trigger), &mut sequence);
        }
    }
    Some(Timing { effects: count(timing), sequence })
}

/// Effects are the time nodes that name a preset class.
fn count(element: &Element) -> usize {
    let own = usize::from(element.is("cTn") && element.attr("presetClass").is_some());
    own + element.elements().map(count).sum::<usize>()
}

fn find<'e>(e: &'e Element, test: &dyn Fn(&Element) -> bool) -> Option<&'e Element> {
    if test(e) {
        return Some(e);
    }
    e.elements().find_map(|c| find(c, test))
}

fn find_all<'e>(e: &'e Element, test: &dyn Fn(&Element) -> bool, out: &mut Vec<&'e Element>) {
    if test(e) {
        out.push(e);
    }
    for c in e.elements() {
        find_all(c, test, out);
    }
}

/// A motion path's points from `path` ("M 0 0 L 0.25 0 C ... E"): the end
/// of each segment, so a curve becomes its end points.
pub(crate) fn parse_path(path: &str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut numbers: Vec<f64> = Vec::new();
    let mut take = 2;
    let unit = f64::from(PATH_UNIT);
    let flush = |numbers: &mut Vec<f64>, take: usize, out: &mut Vec<(i32, i32)>| {
        for chunk in numbers.chunks(take.max(2)) {
            if chunk.len() >= 2 {
                let (x, y) = (chunk[chunk.len() - 2], chunk[chunk.len() - 1]);
                out.push(((x * unit).round() as i32, (y * unit).round() as i32));
            }
        }
        numbers.clear();
    };
    for token in path.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()) {
        match token {
            "M" | "m" | "L" | "l" => {
                flush(&mut numbers, take, &mut out);
                take = 2;
            }
            "C" | "c" => {
                flush(&mut numbers, take, &mut out);
                take = 6;
            }
            "Z" | "z" | "E" | "e" => flush(&mut numbers, take, &mut out),
            n => {
                if let Ok(v) = n.parse::<f64>() {
                    numbers.push(v);
                }
            }
        }
    }
    flush(&mut numbers, take, &mut out);
    out
}

fn write_path(points: &[(i32, i32)]) -> String {
    let unit = f64::from(PATH_UNIT);
    let num = |v: i32| {
        let s = format!("{:.5}", f64::from(v) / unit);
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        if s == "-0" { "0".to_string() } else { s }
    };
    let mut out = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        out.push_str(if i == 0 { "M " } else { " L " });
        out.push_str(&format!("{} {}", num(*x), num(*y)));
    }
    out.push_str(" E");
    out
}

fn collect(e: &Element, trigger: Option<u32>, out: &mut Vec<Effect>) {
    if e.is("cTn")
        && let Some(class) = e.attr("presetClass").and_then(Class::from_ooxml)
    {
        let id = e.attr_i64("presetID").unwrap_or(10) as u32;
        let start = match e.attr("nodeType") {
            Some("withEffect") => Start::WithPrevious,
            Some("afterEffect") => Start::AfterPrevious,
            _ => Start::OnClick,
        };
        let delay = e
            .child("stCondLst")
            .and_then(|l| l.children_named("cond").find_map(|c| c.attr("delay").and_then(|d| d.parse::<u32>().ok())))
            .unwrap_or(0);
        let mut duration = 0;
        longest(e, &mut duration);
        let shape = find(e, &|x| x.is("spTgt")).and_then(|t| t.attr_i64("spid")).unwrap_or(0) as u32;
        let preset = Preset::from_id(class, id);
        let duration_ms = if matches!(preset, Preset::Appear | Preset::Disappear) { 0 } else { duration };
        let direction = Direction::from_subtype(e.attr_i64("presetSubtype").unwrap_or(4) as u32);
        let motion = find(e, &|x| x.is("animMotion")).and_then(|m| m.attr("path")).map(parse_path).unwrap_or_default();
        let mut effect = Effect::new(shape, preset);
        effect.start = start;
        effect.duration_ms = duration_ms;
        effect.delay_ms = delay;
        effect.direction = direction;
        effect.motion = motion;
        effect.trigger = trigger;
        out.push(effect);
        return;
    }
    for c in e.elements() {
        collect(c, trigger, out);
    }
}

/// The longest `dur` of the behaviours under an effect, past the one
/// millisecond `p:set` PowerPoint uses to show a shape.
fn longest(e: &Element, out: &mut u32) {
    for c in e.elements() {
        if c.is("cTn")
            && let Some(d) = c.attr("dur").and_then(|d| d.parse::<u32>().ok())
            && d > 1
        {
            // One that plays back again (Pulse) lasts twice its `dur`.
            let d = if c.attr("autoRev") == Some("1") { d * 2 } else { d };
            *out = (*out).max(d);
        }
        longest(c, out);
    }
}

/// Write the slide's timing from `timing`: the whole `p:timing` made anew
/// from the sequence, or none when the sequence is empty.
pub fn write(root: &mut Element, timing: Option<&Timing>) {
    root.remove_children(&["timing"]);
    let Some(t) = timing.filter(|t| !t.sequence.is_empty()) else { return };
    let mut ids = 3u32;
    let mut next_id = || {
        let id = ids;
        ids += 1;
        id.to_string()
    };
    let (times, _) = crate::timing::schedule(&t.sequence);
    let main: Vec<(&Effect, &Scheduled)> = t.sequence.iter().zip(&times).filter(|(e, _)| e.trigger.is_none()).collect();
    let mut sequences = Vec::new();

    if !main.is_empty() {
        let clicks = click_pars(&main, "indefinite", &mut next_id);
        let mut main = Element::new("p:cTn").with_attr("id", "2").with_attr("dur", "indefinite").with_attr("nodeType", "mainSeq");
        main.children.push(node(children(clicks)));
        let mut seq = Element::new("p:seq").with_attr("concurrent", "1").with_attr("nextAc", "seek");
        seq.children.push(node(main));
        for (list, evt) in [("p:prevCondLst", "onPrev"), ("p:nextCondLst", "onNext")] {
            let mut cond = Element::new("p:cond").with_attr("evt", evt).with_attr("delay", "0");
            let mut tgt = Element::new("p:tgtEl");
            tgt.children.push(node(Element::new("p:sldTgt")));
            cond.children.push(node(tgt));
            let mut l = Element::new(list);
            l.children.push(node(cond));
            seq.children.push(node(l));
        }
        sequences.push(seq);
    }

    let mut triggers: Vec<u32> = t.sequence.iter().filter_map(|e| e.trigger).collect();
    triggers.dedup();
    let mut seen = Vec::new();
    for trigger in triggers {
        if seen.contains(&trigger) {
            continue;
        }
        seen.push(trigger);
        let mine: Vec<(&Effect, &Scheduled)> = t.sequence.iter().zip(&times).filter(|(e, _)| e.trigger == Some(trigger)).collect();
        let on_click = |list: &str| {
            let mut cond = Element::new("p:cond").with_attr("evt", "onClick").with_attr("delay", "0");
            cond.children.push(node(target(trigger)));
            let mut l = Element::new(list);
            l.children.push(node(cond));
            l
        };
        let mut ctn = Element::new("p:cTn")
            .with_attr("id", next_id())
            .with_attr("restart", "whenNotActive")
            .with_attr("fill", "hold")
            .with_attr("evtFilter", "cancelBubble")
            .with_attr("nodeType", "interactiveSeq");
        ctn.children.push(node(on_click("p:stCondLst")));
        let mut end = Element::new("p:endSync").with_attr("evt", "end").with_attr("delay", "0");
        end.children.push(node(Element::new("p:rtn").with_attr("val", "all")));
        ctn.children.push(node(end));
        ctn.children.push(node(children(click_pars(&mine, "0", &mut next_id))));
        let mut seq = Element::new("p:seq").with_attr("concurrent", "1").with_attr("nextAc", "seek");
        seq.children.push(node(ctn));
        seq.children.push(node(on_click("p:nextCondLst")));
        sequences.push(seq);
    }

    let mut root_ctn = Element::new("p:cTn").with_attr("id", "1").with_attr("dur", "indefinite").with_attr("restart", "never").with_attr("nodeType", "tmRoot");
    root_ctn.children.push(node(children(sequences)));
    let mut root_par = Element::new("p:par");
    root_par.children.push(node(root_ctn));
    let mut tn_lst = Element::new("p:tnLst");
    tn_lst.children.push(node(root_par));
    let mut timing = Element::new("p:timing");
    timing.children.push(node(tn_lst));
    root.set_child(timing, &["cSld", "clrMapOvr", "transition", "AlternateContent", "timing", "extLst"]);
}

/// One `p:par` per click: inside it one per group of effects that start
/// together, inside that the effects. `first` is when the first click's
/// group begins: `indefinite` (a click) in the main sequence, `0` in a
/// trigger's.
fn click_pars(effects: &[(&Effect, &Scheduled)], first: &str, next_id: &mut dyn FnMut() -> String) -> Vec<Element> {
    let mut clicks: Vec<Element> = Vec::new();
    let mut current_click: Option<(usize, Element, Vec<Element>)> = None;
    let mut groups: Vec<(u32, Vec<Element>)> = Vec::new();
    let flush_groups = |groups: &mut Vec<(u32, Vec<Element>)>, next_id: &mut dyn FnMut() -> String| -> Vec<Element> {
        groups
            .drain(..)
            .map(|(delay, effects)| {
                let mut ctn = Element::new("p:cTn").with_attr("id", next_id()).with_attr("fill", "hold");
                ctn.children.push(node(cond_list(&delay.to_string())));
                ctn.children.push(node(children(effects)));
                let mut par = Element::new("p:par");
                par.children.push(node(ctn));
                par
            })
            .collect()
    };
    for (e, time) in effects {
        if current_click.as_ref().is_none_or(|(c, _, _)| *c != time.click) {
            if let Some((_, mut outer, mut done)) = current_click.take() {
                done.extend(flush_groups(&mut groups, next_id));
                outer.children.push(node(children(done)));
                let mut par = Element::new("p:par");
                par.children.push(node(outer));
                clicks.push(par);
            }
            let mut outer = Element::new("p:cTn").with_attr("id", next_id()).with_attr("fill", "hold");
            let mut conds = cond_list(first);
            if time.click == 0 {
                let mut begin = Element::new("p:cond").with_attr("evt", "onBegin").with_attr("delay", "0");
                begin.children.push(node(Element::new("p:tn").with_attr("val", "2")));
                conds.children.push(node(begin));
            }
            outer.children.push(node(conds));
            current_click = Some((time.click, outer, Vec::new()));
        }
        let base = time.begin_ms.saturating_sub(e.delay_ms);
        if e.start != Start::WithPrevious || groups.is_empty() {
            if let Some((_, _, done)) = current_click.as_mut() {
                done.extend(flush_groups(&mut groups, next_id));
            }
            groups.push((base, Vec::new()));
        }
        let effect = effect_par(e, next_id);
        groups.last_mut().expect("pushed above").1.push(effect);
    }
    if let Some((_, mut outer, mut done)) = current_click.take() {
        done.extend(flush_groups(&mut groups, next_id));
        outer.children.push(node(children(done)));
        let mut par = Element::new("p:par");
        par.children.push(node(outer));
        clicks.push(par);
    }
    clicks
}

fn node(e: Element) -> Node {
    Node::Element(e)
}

fn children(list: Vec<Element>) -> Element {
    let mut e = Element::new("p:childTnLst");
    e.children = list.into_iter().map(node).collect();
    e
}

fn cond_list(delay: &str) -> Element {
    let mut l = Element::new("p:stCondLst");
    l.children.push(node(Element::new("p:cond").with_attr("delay", delay)));
    l
}

fn target(shape: u32) -> Element {
    let mut tgt = Element::new("p:tgtEl");
    tgt.children.push(node(Element::new("p:spTgt").with_attr("spid", shape.to_string())));
    tgt
}

/// `p:cBhvr` over a shape, its time node lasting `dur` after `delay`.
fn behaviour(shape: u32, dur: u32, delay: Option<u32>, attr: Option<&str>, next_id: &mut dyn FnMut() -> String) -> Element {
    let mut ctn = Element::new("p:cTn").with_attr("id", next_id()).with_attr("dur", dur.max(1).to_string()).with_attr("fill", "hold");
    if let Some(d) = delay {
        ctn.children.push(node(cond_list(&d.to_string())));
    }
    let mut b = Element::new("p:cBhvr");
    b.children.push(node(ctn));
    b.children.push(node(target(shape)));
    if let Some(a) = attr {
        let mut names = Element::new("p:attrNameLst");
        let mut n = Element::new("p:attrName");
        n.children.push(Node::Text(a.to_string()));
        names.children.push(node(n));
        b.children.push(node(names));
    }
    b
}

fn set_visibility(shape: u32, visible: bool, at: u32, next_id: &mut dyn FnMut() -> String) -> Element {
    let mut set = Element::new("p:set");
    set.children.push(node(behaviour(shape, 1, Some(at), Some("style.visibility"), next_id)));
    let mut to = Element::new("p:to");
    to.children.push(node(Element::new("p:strVal").with_attr("val", if visible { "visible" } else { "hidden" })));
    set.children.push(node(to));
    set
}

fn anim_effect(shape: u32, dur: u32, transition: &str, filter: &str, next_id: &mut dyn FnMut() -> String) -> Element {
    let mut e = Element::new("p:animEffect").with_attr("transition", transition).with_attr("filter", filter);
    e.children.push(node(behaviour(shape, dur, None, None, next_id)));
    e
}

/// `p:anim` of one property from one formula to another.
fn anim(shape: u32, dur: u32, attr: &str, from: &str, to: &str, next_id: &mut dyn FnMut() -> String) -> Element {
    let mut a = Element::new("p:anim").with_attr("calcmode", "lin").with_attr("valueType", "num");
    let mut b = behaviour(shape, dur, None, Some(attr), next_id);
    b.set_attr("additive", "base");
    a.children.push(node(b));
    let mut list = Element::new("p:tavLst");
    for (tm, v) in [("0", from), ("100000", to)] {
        let mut tav = Element::new("p:tav").with_attr("tm", tm);
        let mut val = Element::new("p:val");
        val.children.push(node(Element::new("p:strVal").with_attr("val", v)));
        tav.children.push(node(val));
        list.children.push(node(tav));
    }
    a.children.push(node(list));
    a
}

fn effect_par(e: &Effect, next_id: &mut dyn FnMut() -> String) -> Element {
    let shape = e.shape;
    let dur = e.duration_ms;
    let class = e.preset.class();
    let subtype = match e.preset {
        Preset::FlyIn | Preset::FlyOut | Preset::Wipe => e.direction.subtype().to_string(),
        Preset::Zoom | Preset::ZoomOut => "16".into(),
        _ => "0".into(),
    };
    // Where Fly starts or ends off the slide, by direction.
    let off = |d: Direction| match d {
        Direction::Bottom => ("#ppt_x", "1+#ppt_h/2"),
        Direction::Top => ("#ppt_x", "0-#ppt_h/2"),
        Direction::Left => ("0-#ppt_w/2", "#ppt_y"),
        Direction::Right => ("1+#ppt_w/2", "#ppt_y"),
    };
    let wipe = match e.direction {
        Direction::Bottom => "wipe(up)",
        Direction::Top => "wipe(down)",
        Direction::Left => "wipe(right)",
        Direction::Right => "wipe(left)",
    };
    let node_type = match e.start {
        Start::OnClick => "clickEffect",
        Start::WithPrevious => "withEffect",
        Start::AfterPrevious => "afterEffect",
    };
    let mut ctn = Element::new("p:cTn")
        .with_attr("id", next_id())
        .with_attr("presetID", e.preset.id().to_string())
        .with_attr("presetClass", class.ooxml())
        .with_attr("presetSubtype", subtype)
        .with_attr("fill", "hold")
        .with_attr("grpId", "0")
        .with_attr("nodeType", node_type);
    ctn.children.push(node(cond_list(&e.delay_ms.to_string())));
    let mut parts: Vec<Element> = Vec::new();
    let end = dur.saturating_sub(1);
    match e.preset {
        Preset::Appear => parts.push(set_visibility(shape, true, 0, next_id)),
        Preset::Fade => {
            parts.push(set_visibility(shape, true, 0, next_id));
            parts.push(anim_effect(shape, dur, "in", "fade", next_id));
        }
        Preset::Wipe => {
            parts.push(set_visibility(shape, true, 0, next_id));
            parts.push(anim_effect(shape, dur, "in", wipe, next_id));
        }
        Preset::FlyIn => {
            parts.push(set_visibility(shape, true, 0, next_id));
            let (x, y) = off(e.direction);
            parts.push(anim(shape, dur, "ppt_x", x, "#ppt_x", next_id));
            parts.push(anim(shape, dur, "ppt_y", y, "#ppt_y", next_id));
        }
        Preset::Zoom => {
            parts.push(set_visibility(shape, true, 0, next_id));
            parts.push(anim(shape, dur, "ppt_w", "0", "#ppt_w", next_id));
            parts.push(anim(shape, dur, "ppt_h", "0", "#ppt_h", next_id));
            parts.push(anim_effect(shape, dur, "in", "fade", next_id));
        }
        Preset::Pulse | Preset::GrowShrink => {
            let by = if e.preset == Preset::Pulse { "105000" } else { "150000" };
            let mut s = Element::new("p:animScale");
            let mut b = behaviour(shape, if e.preset == Preset::Pulse { dur / 2 } else { dur }, None, None, next_id);
            if e.preset == Preset::Pulse
                && let Some(c) = b.child_mut("cTn")
            {
                c.set_attr("autoRev", "1");
            }
            s.children.push(node(b));
            s.children.push(node(Element::new("p:by").with_attr("x", by).with_attr("y", by)));
            parts.push(s);
        }
        Preset::Spin => {
            let mut r = Element::new("p:animRot").with_attr("by", "21600000");
            r.children.push(node(behaviour(shape, dur, None, Some("r"), next_id)));
            parts.push(r);
        }
        Preset::Transparency => {
            let mut set = Element::new("p:set");
            set.children.push(node(behaviour(shape, dur, None, Some("style.opacity"), next_id)));
            let mut to = Element::new("p:to");
            to.children.push(node(Element::new("p:strVal").with_attr("val", "0.5")));
            set.children.push(node(to));
            parts.push(set);
        }
        Preset::Disappear => parts.push(set_visibility(shape, false, 0, next_id)),
        Preset::FadeOut => {
            parts.push(anim_effect(shape, dur, "out", "fade", next_id));
            parts.push(set_visibility(shape, false, end, next_id));
        }
        Preset::FlyOut => {
            let (x, y) = off(e.direction);
            parts.push(anim(shape, dur, "ppt_x", "#ppt_x", x, next_id));
            parts.push(anim(shape, dur, "ppt_y", "#ppt_y", y, next_id));
            parts.push(set_visibility(shape, false, end, next_id));
        }
        Preset::ZoomOut => {
            parts.push(anim(shape, dur, "ppt_w", "#ppt_w", "0", next_id));
            parts.push(anim(shape, dur, "ppt_h", "#ppt_h", "0", next_id));
            parts.push(anim_effect(shape, dur, "out", "fade", next_id));
            parts.push(set_visibility(shape, false, end, next_id));
        }
        Preset::Path => {
            let mut m = Element::new("p:animMotion")
                .with_attr("origin", "layout")
                .with_attr("path", write_path(&e.motion))
                .with_attr("pathEditMode", "relative")
                .with_attr("ptsTypes", "A".repeat(e.motion.len().max(1)));
            let mut b = behaviour(shape, dur, None, Some("ppt_x"), next_id);
            if let Some(names) = b.child_mut("attrNameLst") {
                let mut n = Element::new("p:attrName");
                n.children.push(Node::Text("ppt_y".into()));
                names.children.push(node(n));
            }
            m.children.push(node(b));
            let (x, y) = e.motion.last().copied().unwrap_or((0, 0));
            m.children.push(node(Element::new("p:rCtr").with_attr("x", (x / 2).to_string()).with_attr("y", (y / 2).to_string())));
            parts.push(m);
        }
        Preset::Other(_) => {}
    }
    ctn.children.push(node(children(parts)));
    let mut par = Element::new("p:par");
    par.children.push(node(ctn));
    par
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sequence_survives_writing_and_reading() {
        let mut seq = vec![
            Effect::new(2, Preset::Fade),
            Effect::new(3, Preset::FlyIn),
            Effect::new(4, Preset::Spin),
            Effect::new(2, Preset::FadeOut),
            Effect::new(5, Preset::Appear),
        ];
        seq[1].start = Start::WithPrevious;
        seq[2].start = Start::AfterPrevious;
        seq[2].delay_ms = 250;
        seq[1].direction = Direction::Right;
        let mut path = Effect::path(5, crate::timing::PathKind::Diagonal);
        path.start = Start::AfterPrevious;
        seq.push(path);
        seq.push(Effect::path(3, crate::timing::PathKind::Circle));
        let mut triggered = Effect::new(4, Preset::Wipe);
        triggered.trigger = Some(2);
        triggered.direction = Direction::Left;
        seq.push(triggered);
        let mut also = Effect::new(5, Preset::Pulse);
        also.trigger = Some(2);
        also.start = Start::AfterPrevious;
        seq.push(also);
        let timing = Timing { effects: seq.len(), sequence: seq.clone() };
        let mut root = Element::new("p:sld");
        root.children.push(node(Element::new("p:cSld")));
        write(&mut root, Some(&timing));
        let text = crate::xml::Document::new(root.clone()).to_bytes();
        let back = crate::xml::parse(&text).unwrap();
        let read_back = read(&back.root).unwrap();
        // Triggered effects come back after the main sequence.
        assert_eq!(read_back.sequence, seq);
        assert_eq!(read_back.effects, 9);
        write(&mut root, None);
        assert!(root.child("timing").is_none());
    }
}
