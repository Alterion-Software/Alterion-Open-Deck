//! Typing into a text body: inserting, deleting and formatting a stretch of
//! it, keeping the formatting of the runs around the change.
//!
//! A position is a character index into the body's plain text, which joins
//! paragraphs with `\n` and writes a line break as `\u{b}` (see
//! [`TextBody::plain_text`]), so the editor can treat the body as one string.

use crate::text::{Paragraph, Run, RunProps, TextBody};

/// How many characters a run counts for.
fn run_len(run: &Run) -> usize {
    run.text().chars().count()
}

fn para_len(p: &Paragraph) -> usize {
    p.runs.iter().map(run_len).sum()
}

/// The body's length in characters, counting each paragraph end as one.
pub fn len(body: &TextBody) -> usize {
    let n: usize = body.paragraphs.iter().map(para_len).sum();
    n + body.paragraphs.len().saturating_sub(1)
}

/// A position as paragraph and offset within it.
pub fn locate(body: &TextBody, at: usize) -> (usize, usize) {
    let mut left = at;
    for (i, p) in body.paragraphs.iter().enumerate() {
        let n = para_len(p);
        if left <= n || i + 1 == body.paragraphs.len() {
            return (i, left.min(n));
        }
        left -= n + 1;
    }
    (0, 0)
}

/// A paragraph and offset as a position.
pub fn position(body: &TextBody, paragraph: usize, offset: usize) -> usize {
    body.paragraphs.iter().take(paragraph).map(|p| para_len(p) + 1).sum::<usize>() + offset
}

/// Split runs at a character offset. A field is not cut: it goes to the
/// side its start is on.
fn split_runs(runs: Vec<Run>, at: usize) -> (Vec<Run>, Vec<Run>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut seen = 0;
    for run in runs {
        let n = run_len(&run);
        if seen + n <= at {
            left.push(run);
        } else if seen >= at {
            right.push(run);
        } else {
            match run {
                Run::Text { props, text } => {
                    let cut = at - seen;
                    let a: String = text.chars().take(cut).collect();
                    let b: String = text.chars().skip(cut).collect();
                    left.push(Run::Text { props: props.clone(), text: a });
                    right.push(Run::Text { props, text: b });
                }
                other => left.push(other),
            }
        }
        seen += n;
    }
    (left, right)
}

/// Join neighbouring text runs that look the same and drop empty ones, so
/// typing does not leave a run per keystroke.
fn tidy(runs: &mut Vec<Run>) {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for run in runs.drain(..) {
        if let Run::Text { text, .. } = &run
            && text.is_empty()
        {
            continue;
        }
        if let (Some(Run::Text { props: lp, text: lt }), Run::Text { props, text }) = (out.last_mut(), &run)
            && lp == props
        {
            lt.push_str(text);
            continue;
        }
        out.push(run);
    }
    *runs = out;
}

/// The look typed text takes at a split: the run before it, else the run
/// after it, else the paragraph's end.
fn props_at(left: &[Run], right: &[Run], p: &Paragraph) -> RunProps {
    left.iter()
        .rev()
        .find(|r| matches!(r, Run::Text { .. }))
        .or(left.last())
        .or(right.first())
        .map(|r| r.props().clone())
        .or_else(|| p.end.clone())
        .unwrap_or_default()
}

/// Runs for one line of typed text, with `\u{b}` as line breaks.
fn runs_of(text: &str, props: &RunProps) -> Vec<Run> {
    let mut out = Vec::new();
    for (i, piece) in text.split('\u{b}').enumerate() {
        if i > 0 {
            out.push(Run::Break { props: props.clone() });
        }
        if !piece.is_empty() {
            out.push(Run::Text { props: props.clone(), text: piece.to_string() });
        }
    }
    out
}

/// Insert `text` at `at`. A `\n` in it starts a new paragraph, which takes
/// the paragraph properties of the one it was split from. Returns the
/// position after the inserted text.
pub fn insert(body: &mut TextBody, at: usize, text: &str) -> usize {
    insert_styled(body, at, text, None)
}

/// Insert with a look of its own, as typing after picking Bold with nothing
/// selected does.
pub fn insert_styled(body: &mut TextBody, at: usize, text: &str, look: Option<&RunProps>) -> usize {
    if body.paragraphs.is_empty() {
        body.paragraphs.push(Paragraph::default());
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (pi, off) = locate(body, at);
    let p = &mut body.paragraphs[pi];
    let (mut left, right) = split_runs(std::mem::take(&mut p.runs), off);
    let props = look.cloned().unwrap_or_else(|| props_at(&left, &right, p));
    let lines: Vec<&str> = text.split('\n').collect();
    left.extend(runs_of(lines[0], &props));
    if lines.len() == 1 {
        left.extend(right);
        p.runs = left;
        tidy(&mut p.runs);
        return at + text.chars().count();
    }
    p.runs = left;
    tidy(&mut p.runs);
    let para_props = p.props.clone();
    let end = p.end.take();
    p.end = Some(props.clone());
    let mut new = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(1) {
        let mut runs = runs_of(line, &props);
        let last = i + 1 == lines.len();
        if last {
            runs.extend(right.clone());
        }
        tidy(&mut runs);
        new.push(Paragraph { props: para_props.clone(), runs, end: if last { end.clone() } else { Some(props.clone()) } });
    }
    for (k, para) in new.into_iter().enumerate() {
        body.paragraphs.insert(pi + 1 + k, para);
    }
    at + text.chars().count()
}

/// Delete the characters from `from` to `to`. Deleting a paragraph end joins
/// the two paragraphs, the first keeping its properties.
pub fn delete(body: &mut TextBody, from: usize, to: usize) {
    let (from, to) = (from.min(to), from.max(to));
    if from == to || body.paragraphs.is_empty() {
        return;
    }
    let (p1, o1) = locate(body, from);
    let (p2, o2) = locate(body, to);
    if p1 == p2 {
        let p = &mut body.paragraphs[p1];
        let (left, rest) = split_runs(std::mem::take(&mut p.runs), o1);
        let (_, right) = split_runs(rest, o2 - o1);
        p.runs = left;
        p.runs.extend(right);
        tidy(&mut p.runs);
        return;
    }
    let tail = {
        let p = &mut body.paragraphs[p2];
        let (_, right) = split_runs(std::mem::take(&mut p.runs), o2);
        (right, p.end.take())
    };
    let first = &mut body.paragraphs[p1];
    let (left, _) = split_runs(std::mem::take(&mut first.runs), o1);
    first.runs = left;
    first.runs.extend(tail.0);
    first.end = tail.1.or(first.end.take());
    tidy(&mut first.runs);
    body.paragraphs.drain(p1 + 1..=p2);
}

/// The text from `from` to `to`.
pub fn slice(body: &TextBody, from: usize, to: usize) -> String {
    let (from, to) = (from.min(to), from.max(to));
    body.plain_text().chars().skip(from).take(to - from).collect()
}

/// Change the look of the runs from `from` to `to`, cutting runs at the ends.
pub fn restyle(body: &mut TextBody, from: usize, to: usize, change: &impl Fn(&mut RunProps)) {
    let (from, to) = (from.min(to), from.max(to));
    if from == to {
        return;
    }
    let (p1, o1) = locate(body, from);
    let (p2, o2) = locate(body, to);
    for (pi, p) in body.paragraphs.iter_mut().enumerate().take(p2 + 1).skip(p1) {
        let n = para_len(p);
        let start = if pi == p1 { o1 } else { 0 };
        let end = if pi == p2 { o2 } else { n };
        let (left, rest) = split_runs(std::mem::take(&mut p.runs), start);
        let (mut mid, right) = split_runs(rest, end - start);
        for run in &mut mid {
            change(run.props_mut());
        }
        // A paragraph wholly covered takes the look at its end too, so a
        // line typed after it keeps it.
        if start == 0 && end == n {
            let mut e = p.end.take().unwrap_or_default();
            change(&mut e);
            p.end = Some(e);
        }
        p.runs = left;
        p.runs.extend(mid);
        p.runs.extend(right);
        tidy(&mut p.runs);
    }
}
/// How Change Case rewrites text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Sentence,
    Lower,
    Upper,
    Capitalise,
    Toggle,
}

/// Rewrite the text between two positions in another case, keeping every
/// run's look. Sentence case and Capitalise Each Word look at the
/// character before each one, across runs.
pub fn change_case(body: &mut TextBody, from: usize, to: usize, case: Case) {
    let (from, to) = (from.min(to), from.max(to));
    if from == to {
        return;
    }
    let (p1, o1) = locate(body, from);
    let (p2, o2) = locate(body, to);
    for (pi, p) in body.paragraphs.iter_mut().enumerate().take(p2 + 1).skip(p1) {
        let n = para_len(p);
        let start = if pi == p1 { o1 } else { 0 };
        let end = if pi == p2 { o2 } else { n };
        let before: Vec<char> = p.runs.iter().flat_map(|r| match r {
            Run::Text { text, .. } => text.chars().collect::<Vec<_>>(),
            other => vec![' '; run_len(other)],
        }).take(start).collect();
        let mut prev = before.last().copied();
        let mut sentence_start = before.iter().rev().find(|c| !c.is_whitespace()).is_none_or(|c| matches!(c, '.' | '!' | '?'));
        let (left, rest) = split_runs(std::mem::take(&mut p.runs), start);
        let (mut mid, right) = split_runs(rest, end - start);
        for run in &mut mid {
            if let Run::Text { text, .. } = run {
                let mut out = String::with_capacity(text.len());
                for c in text.chars() {
                    let word_start = prev.is_none_or(|p| !p.is_alphanumeric() && p != '\'');
                    let next: String = match case {
                        Case::Lower => c.to_lowercase().collect(),
                        Case::Upper => c.to_uppercase().collect(),
                        Case::Toggle => if c.is_uppercase() { c.to_lowercase().collect() } else { c.to_uppercase().collect() },
                        Case::Capitalise => if word_start { c.to_uppercase().collect() } else { c.to_lowercase().collect() },
                        Case::Sentence => if sentence_start && c.is_alphanumeric() { c.to_uppercase().collect() } else { c.to_lowercase().collect() },
                    };
                    out.push_str(&next);
                    if c.is_alphanumeric() {
                        sentence_start = false;
                    } else if matches!(c, '.' | '!' | '?') {
                        sentence_start = true;
                    }
                    prev = Some(c);
                }
                *text = out;
            }
        }
        p.runs = left;
        p.runs.extend(mid);
        p.runs.extend(right);
        tidy(&mut p.runs);
    }
}


/// The look at a position: of the character before it, as the ribbon shows
/// it with the caret there.
pub fn props_at_position(body: &TextBody, at: usize) -> RunProps {
    let (pi, off) = locate(body, at);
    let Some(p) = body.paragraphs.get(pi) else { return RunProps::default() };
    let (left, right) = split_runs(p.runs.clone(), off);
    props_at(&left, &right, p)
}

/// The paragraphs a stretch touches.
pub fn paragraphs_of(body: &TextBody, from: usize, to: usize) -> std::ops::RangeInclusive<usize> {
    let a = locate(body, from.min(to)).0;
    let b = locate(body, from.max(to)).0;
    a..=b
}

/// Where a word starts and ends around a position, for a double click.
pub fn word_at(body: &TextBody, at: usize) -> (usize, usize) {
    let chars: Vec<char> = body.plain_text().chars().collect();
    let at = at.min(chars.len());
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    let mut a = at;
    while a > 0 && is_word(chars[a - 1]) {
        a -= 1;
    }
    let mut b = at;
    while b < chars.len() && is_word(chars[b]) {
        b += 1;
    }
    (a, b)
}

/// The start of the word before a position, for Ctrl+Left and Ctrl+Backspace.
pub fn word_left(body: &TextBody, at: usize) -> usize {
    let chars: Vec<char> = body.plain_text().chars().collect();
    let mut i = at.min(chars.len());
    while i > 0 && !chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    while i > 0 && chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    i
}

/// The end of the word after a position, for Ctrl+Right and Ctrl+Delete.
pub fn word_right(body: &TextBody, at: usize) -> usize {
    let chars: Vec<char> = body.plain_text().chars().collect();
    let mut i = at.min(chars.len());
    while i < chars.len() && chars[i].is_alphanumeric() {
        i += 1;
    }
    while i < chars.len() && !chars[i].is_alphanumeric() {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Hpt;

    fn two_looks() -> TextBody {
        let bold = RunProps { bold: Some(true), ..RunProps::default() };
        TextBody {
            paragraphs: vec![Paragraph {
                runs: vec![
                    Run::Text { props: RunProps::default(), text: "plain ".into() },
                    Run::Text { props: bold, text: "bold".into() },
                ],
                ..Paragraph::default()
            }],
            ..TextBody::default()
        }
    }

    #[test]
    fn typing_inside_a_run_takes_its_look() {
        let mut body = two_looks();
        let at = insert(&mut body, 8, "XX");
        assert_eq!(at, 10);
        assert_eq!(body.plain_text(), "plain boXXld");
        assert_eq!(body.paragraphs[0].runs.len(), 2, "the bold run grew rather than split");
    }

    #[test]
    fn enter_splits_and_backspace_joins() {
        let mut body = two_looks();
        insert(&mut body, 6, "\n");
        assert_eq!(body.paragraphs.len(), 2);
        assert_eq!(body.plain_text(), "plain \nbold");
        delete(&mut body, 6, 7);
        assert_eq!(body.paragraphs.len(), 1);
        assert_eq!(body.plain_text(), "plain bold");
        assert_eq!(body.paragraphs[0].runs.len(), 2, "the looks survive the round trip");
    }

    #[test]
    fn deleting_across_paragraphs_keeps_the_ends() {
        let mut body = TextBody::empty();
        body.set_plain_text("one\ntwo\nthree");
        delete(&mut body, 2, 9);
        assert_eq!(body.plain_text(), "onhree");
        assert_eq!(locate(&body, 3), (0, 3));
    }

    #[test]
    fn restyling_a_stretch_cuts_runs_at_its_edges() {
        let mut body = TextBody::empty();
        body.set_plain_text("abcdef");
        restyle(&mut body, 2, 4, &|p| p.size = Some(Hpt(4000)));
        let runs = &body.paragraphs[0].runs;
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].text(), "cd");
        assert_eq!(props_at_position(&body, 4).size, Some(Hpt(4000)));
        assert_eq!(props_at_position(&body, 1).size, None);
    }

    #[test]
    fn positions_and_words() {
        let mut body = TextBody::empty();
        body.set_plain_text("hello world\nnext");
        assert_eq!(locate(&body, 12), (1, 0));
        assert_eq!(position(&body, 1, 2), 14);
        assert_eq!(len(&body), 16);
        assert_eq!(word_at(&body, 8), (6, 11));
        assert_eq!(word_left(&body, 11), 6);
        assert_eq!(word_right(&body, 0), 6);
        assert_eq!(slice(&body, 6, 13), "world\nn");
    }

    #[test]
    fn typing_into_an_empty_body_works() {
        let mut body = TextBody::default();
        insert(&mut body, 0, "Hi\nthere");
        assert_eq!(body.plain_text(), "Hi\nthere");
    }

    #[test]
    fn change_case_keeps_runs() {
        let mut body = TextBody::default();
        insert(&mut body, 0, "hello world. again here");
        change_case(&mut body, 0, 23, Case::Sentence);
        assert_eq!(body.plain_text(), "Hello world. Again here");
        change_case(&mut body, 0, 23, Case::Capitalise);
        assert_eq!(body.plain_text(), "Hello World. Again Here");
        change_case(&mut body, 6, 11, Case::Upper);
        assert_eq!(body.plain_text(), "Hello WORLD. Again Here");
        change_case(&mut body, 0, 5, Case::Toggle);
        assert_eq!(body.plain_text(), "hELLO WORLD. Again Here");
    }

}
