//! Title bar, Quick Access Toolbar, tab strip and the ribbon itself.
//!
//! Tab, group and command names follow PowerPoint, so the muscle memory
//! carries over. Every button drawn does something: a command that is not
//! built is not drawn, so the ribbon is an honest account of what the
//! application can do. The frame (tab strip, pinning, the button kit) is the
//! shell's, in `alterion_shell::ribbon`.

use adk_core::edit::{BulletChoice, Effect, Order};
use adk_core::text::{Align, Anchor};
use adk_core::typing::Case;
use adk_core::theme::BUILT_IN;
use adk_core::transition::{GALLERY, Transition};
use alterion_shell::controls::MenuOption;
use alterion_shell::fontlist::{FontBox, Sources};
use alterion_shell::ribbon::{
    ComboBox, Kit as Pieces, LARGE, RibbonFrame, RibbonHost, RibbonView, SMALL, col, qat_button, row,
};
use alterion_shell::theme::ActiveTheme;
use gpui::{AnyElement, App, AppContext as _, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};

use crate::keymap::Action;
use crate::state::{AlignTo, AppState, BackstagePage, Dialog, Edit, PictureFor, RibbonTab, View};
use crate::workspace::{Shared, run_action};

/// The buttons a group is built from, for this ribbon.
pub type Kit = Pieces<Ribbon>;

/// A command that is one change to the state.
fn act(f: impl Fn(&mut AppState) + 'static) -> impl Fn(&Shared, &mut Window, &mut App) + 'static {
    move |shared: &Shared, _: &mut Window, cx: &mut App| shared.state.edit(cx, |s| f(s))
}

/// A command the keyboard has too, run exactly as the keyboard runs it.
fn key(action: Action) -> impl Fn(&Shared, &mut Window, &mut App) + 'static {
    move |shared: &Shared, window: &mut Window, cx: &mut App| run_action(shared, action, window, cx)
}

/// The font sizes the Font Size box offers, as PowerPoint's does.
pub const FONT_SIZES: [&str; 22] = [
    "8", "9", "10", "10.5", "11", "12", "14", "16", "18", "20", "24", "28", "32", "36", "40", "44", "48", "54", "60",
    "66", "72", "80",
];

/// The colours the colour menus offer, with their names.
pub const SWATCHES: [(u32, &str); 16] = [
    (0x000000, "Black"),
    (0xFFFFFF, "White"),
    (0x595959, "Dark Grey"),
    (0xA6A6A6, "Grey"),
    (0xC00000, "Dark Red"),
    (0xFF0000, "Red"),
    (0xFFC000, "Orange"),
    (0xFFFF00, "Yellow"),
    (0x92D050, "Light Green"),
    (0x00B050, "Green"),
    (0x00B0F0, "Light Blue"),
    (0x0070C0, "Blue"),
    (0x002060, "Dark Blue"),
    (0x7030A0, "Purple"),
    (0x2F7F86, "Teal"),
    (0xD9774B, "Terracotta"),
];

/// The shapes Insert, Shapes offers, as (preset, name).
pub const SHAPES: [(&str, &str); 20] = [
    ("rect", "Rectangle"),
    ("roundRect", "Rounded Rectangle"),
    ("ellipse", "Oval"),
    ("triangle", "Isosceles Triangle"),
    ("rtTriangle", "Right Triangle"),
    ("diamond", "Diamond"),
    ("pentagon", "Pentagon"),
    ("hexagon", "Hexagon"),
    ("octagon", "Octagon"),
    ("parallelogram", "Parallelogram"),
    ("trapezoid", "Trapezoid"),
    ("star5", "Star: 5 Points"),
    ("rightArrow", "Arrow: Right"),
    ("leftArrow", "Arrow: Left"),
    ("upArrow", "Arrow: Up"),
    ("downArrow", "Arrow: Down"),
    ("chevron", "Arrow: Chevron"),
    ("wedgeRectCallout", "Speech Bubble: Rectangle"),
    ("heart", "Heart"),
    ("cloud", "Cloud"),
];

fn colour_options(none: &str) -> Vec<MenuOption> {
    let mut options: Vec<MenuOption> =
        SWATCHES.iter().map(|(v, name)| MenuOption::new("palette", name, &format!("{v:06x}"))).collect();
    options.push(MenuOption::separator());
    options.push(MenuOption::new("no-colour", none, "none"));
    options
}

fn parse_colour(value: &str) -> Option<u32> {
    u32::from_str_radix(value, 16).ok()
}

/// A size as PowerPoint writes it: 18, not 18.0.
fn points_text(points: f64) -> String {
    if points <= 0.0 {
        String::new()
    } else if points.fract() == 0.0 {
        format!("{}", points as i32)
    } else {
        format!("{points:.1}")
    }
}

pub struct TitleBar {
    shared: Shared,
}

impl TitleBar {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self { shared: shared.clone() }
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = *cx.colours();
        let state = self.shared.state.clone();
        let (title, can_undo, can_redo, undo_label) = {
            let s = state.read(cx);
            (s.title(), s.can_undo(), s.can_redo(), s.undo_label())
        };
        let undo_tip = match undo_label {
            Some(label) => format!("Undo {label} (Ctrl+Z)"),
            None => "Undo (Ctrl+Z)".into(),
        };
        let quick = |id: &'static str, glyph: &'static str, tip: String, enabled: bool, action: Action| {
            let shared = self.shared.clone();
            qat_button(id, alterion_shell::icons::icon(glyph, 15.0, cx), &c)
                .tooltip(alterion_shell::controls::Tooltip::text(tip))
                .map(|b| {
                    if enabled {
                        b.on_click(move |_, window, cx| run_action(&shared, action, window, cx))
                    } else {
                        b.opacity(0.32)
                    }
                })
                .into_any_element()
        };
        let buttons = vec![
            quick("qat-save", "save", "Save (Ctrl+S)".into(), true, Action::Save),
            quick("qat-undo", "undo", undo_tip, can_undo, Action::Undo),
            quick("qat-redo", "redo", "Redo (Ctrl+Y)".into(), can_redo, Action::Redo),
            quick("qat-show", "next-over", "Start From Beginning (F5)".into(), true, Action::StartShow),
        ];
        alterion_shell::ribbon::title_bar(title, buttons, crate::workspace::ask_to_quit(&state), window, cx)
    }
}

pub struct Ribbon {
    shared: Shared,
    frame: RibbonFrame,
    family: Entity<FontBox>,
    size: Entity<ComboBox>,
}

impl Ribbon {
    pub fn new(shared: &Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        let state = shared.state.clone();
        let family = {
            let (read, theme, recent, write) = (state.clone(), state.clone(), state.clone(), state.clone());
            let sources = Sources {
                current: Box::new(move |cx| read.read(cx).text_look().family),
                theme: Box::new(move |cx| {
                    let s = theme.read(cx);
                    let Some(t) = s.pres.themes.first() else { return Vec::new() };
                    vec![(t.major_latin.clone(), "Headings"), (t.minor_latin.clone(), "Body")]
                }),
                recent: Box::new(move |cx| recent.read(cx).recent_fonts.clone()),
                pick: Box::new(move |family, cx| write.edit(cx, |s| s.set_font(family))),
            };
            cx.new(|cx| FontBox::new((138.0, 22.0), sources, window, cx))
        };
        let size = {
            let (read, write) = (state.clone(), state.clone());
            let now = points_text(state.read(cx).text_look().points);
            cx.new(|cx| {
                ComboBox::new("combo-size", "Size", 54.0, &now, window, cx)
                    .follow(move |cx| points_text(read.read(cx).text_look().points))
                    .options(|| FONT_SIZES.iter().map(|s| s.to_string()).collect())
                    .on_pick(move |value, cx| {
                        if let Ok(points) = value.trim().parse::<f64>()
                            && (1.0..=4000.0).contains(&points)
                        {
                            write.edit(cx, |s| s.set_size(points));
                        }
                    })
            })
        };
        Self { shared: shared.clone(), frame: RibbonFrame::default(), family, size }
    }

    fn home_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (look, has_selection, layouts, painting) = {
            let s = k.host.state.read(cx);
            (s.text_look(), !s.selected.is_empty() || s.editing.is_some(), s.layouts(), s.painter.is_some())
        };
        let cx: &App = cx;
        let separator = || div().w(px(1.0)).h(px(15.0)).mx(px(4.0)).bg(k.c.line).into_any_element();

        let clipboard = vec![
            k.big("home-paste", "paste", "Paste", true, key(Action::Paste), cx),
            col(vec![
                k.small("home-cut", "cut", "Cut", has_selection, key(Action::Cut), cx),
                k.small("home-copy", "copy", "Copy", has_selection, key(Action::Copy), cx),
                k.small("home-duplicate", "copy", "Duplicate", true, key(Action::Duplicate), cx),
            ]),
            col(vec![
                k.menu(
                    ("home-paste-special", "paste"), "Paste Special", SMALL,
                    vec![
                        MenuOption::new("paste", "Use Destination Theme", "dest"),
                        MenuOption::new("image", "Picture", "picture"),
                        MenuOption::new("shape-text", "Keep Text Only", "text"),
                    ],
                    |shared, value, _, cx| match value {
                        "picture" => shared.state.edit(cx, |s| s.paste_as_picture()),
                        "text" => shared.state.edit(cx, |s| s.paste_text_only()),
                        _ => crate::workspace::paste(shared, cx),
                    },
                    cx,
                ),
                k.small("home-painter", "palette", if painting { "Format Painter (on)" } else { "Format Painter" }, has_selection || painting, act(|s| s.pick_up_format()), cx),
            ]),
        ];

        let slides = vec![
            layout_menu(k, "home-new-slide", "New Slide", &layouts, true, cx),
            col(vec![
                layout_menu(k, "home-layout", "Layout", &layouts, false, cx),
                k.small("home-reset", "history", "Reset", true, act(|s| {
                    if let Some(layout) = s.current().map(|sl| sl.layout) {
                        s.set_layout(layout);
                    }
                }), cx),
                k.small("home-delete-slide", "trash", "Delete Slide", true, act(|s| {
                    let i = s.slide;
                    s.delete_slide(i)
                }), cx),
            ]),
        ];

        let font = col(vec![
            row(vec![
                div().child(self.family.clone()).into_any_element(),
                div().child(self.size.clone()).into_any_element(),
                k.icon_button("font-grow", "grow-font", "Increase Font Size (Ctrl+])", key(Action::GrowFont), cx),
                k.icon_button("font-shrink", "shrink-font", "Decrease Font Size (Ctrl+[)", key(Action::ShrinkFont), cx),
                k.icon_button("font-clear", "clear", "Clear All Formatting", act(|s| s.clear_formatting()), cx),
            ]),
            row(vec![
                k.toggle("font-bold", "bold", "Bold (Ctrl+B)", look.bold, key(Action::Bold), cx),
                k.toggle("font-italic", "italic", "Italic (Ctrl+I)", look.italic, key(Action::Italic), cx),
                k.toggle("font-underline", "underline", "Underline (Ctrl+U)", look.underline, key(Action::Underline), cx),
                k.toggle("font-strike", "strikethrough", "Strikethrough", look.strike, act(|s| s.toggle_strike()), cx),
                k.toggle("font-shadow", "shape-text", "Text Shadow", look.shadow, act(|s| s.toggle_shadow()), cx),
                k.menu(
                    ("font-spacing", "scale"), "", SMALL,
                    [("Very Tight", "-300"), ("Tight", "-150"), ("Normal", "0"), ("Loose", "300"), ("Very Loose", "600")]
                        .iter()
                        .map(|(label, v)| MenuOption::new("scale", label, v).checked(look.spacing.to_string() == *v))
                        .collect(),
                    |shared, value, _, cx| {
                        if let Ok(spc) = value.parse::<i32>() {
                            shared.state.edit(cx, |s| s.set_char_spacing(spc))
                        }
                    },
                    cx,
                ),
                k.menu(
                    ("font-case", "tag"), "", SMALL,
                    vec![
                        MenuOption::new("tag", "Sentence case.", "sentence"),
                        MenuOption::new("tag", "lowercase", "lower"),
                        MenuOption::new("tag", "UPPERCASE", "upper"),
                        MenuOption::new("tag", "Capitalize Each Word", "capital"),
                        MenuOption::new("tag", "tOGGLE cASE", "toggle"),
                    ],
                    |shared, value, _, cx| {
                        let case = match value {
                            "lower" => Case::Lower,
                            "upper" => Case::Upper,
                            "capital" => Case::Capitalise,
                            "toggle" => Case::Toggle,
                            _ => Case::Sentence,
                        };
                        shared.state.edit(cx, |s| s.change_case(case))
                    },
                    cx,
                ),
                separator(),
                k.menu(
                    ("font-highlight", "fill-color"), "", SMALL,
                    {
                        let mut options = vec![MenuOption::new("no-colour", "No Color", "")];
                        for (name, hex) in [("Yellow", "FFFF00"), ("Bright Green", "00FF00"), ("Turquoise", "00FFFF"), ("Pink", "FF00FF"), ("Blue", "0000FF"), ("Red", "FF0000"), ("Gray", "C0C0C0")] {
                            options.push(MenuOption::new("fill-color", name, hex));
                        }
                        options
                    },
                    |shared, value, _, cx| shared.state.edit(cx, |s| s.set_highlight(u32::from_str_radix(value, 16).ok())),
                    cx,
                ),
                k.menu(
                    ("font-colour", "font-color"), "", SMALL, colour_options("Automatic"),
                    |shared, value, _, cx| shared.state.edit(cx, |s| s.set_text_colour(parse_colour(value))),
                    cx,
                ),
            ]),
        ]);

        let align_button = |id: &'static str, glyph: &'static str, tip: &'static str, how: Align, action: Action| {
            k.toggle(id, glyph, tip, look.align == Some(how), key(action), cx)
        };
        let bullet_on = |b: &BulletChoice| matches!(b, BulletChoice::Char(_));
        let numbered = |b: &BulletChoice| matches!(b, BulletChoice::Number(_));
        let paragraph = col(vec![
            row(vec![
                k.menu(
                    ("para-bullets", "outline"), "", SMALL,
                    vec![
                        MenuOption::new("outline", "Filled Round Bullets", "2022").checked(look.bullet.as_ref().is_some_and(bullet_on)),
                        MenuOption::new("outline", "Hollow Square Bullets", "25a1"),
                        MenuOption::new("outline", "Arrow Bullets", "27a2"),
                        MenuOption::new("outline", "Check Mark Bullets", "2713"),
                        MenuOption::new("outline", "Dash Bullets", "2013"),
                        MenuOption::separator(),
                        MenuOption::new("x", "None", ""),
                    ],
                    |shared, value, _, cx| {
                        // The values are code points, so the source never holds a glyph the
                        // interface font lacks.
                        let glyph = u32::from_str_radix(value, 16).ok().and_then(char::from_u32);
                        let choice = glyph.map_or(BulletChoice::None, |g| BulletChoice::Char(g.to_string()));
                        shared.state.edit(cx, |s| s.set_bullets(choice.clone()))
                    },
                    cx,
                ),
                k.menu(
                    ("para-numbering", "outline-number"), "", SMALL,
                    vec![
                        MenuOption::new("outline-number", "1. 2. 3.", "arabicPeriod").checked(look.bullet.as_ref().is_some_and(numbered)),
                        MenuOption::new("outline-number", "1) 2) 3)", "arabicParenR"),
                        MenuOption::new("outline-number", "I. II. III.", "romanUcPeriod"),
                        MenuOption::new("outline-number", "A. B. C.", "alphaUcPeriod"),
                        MenuOption::new("outline-number", "a) b) c)", "alphaLcParenR"),
                        MenuOption::new("outline-number", "i. ii. iii.", "romanLcPeriod"),
                        MenuOption::separator(),
                        MenuOption::new("x", "None", ""),
                    ],
                    |shared, value, _, cx| {
                        let choice = if value.is_empty() { BulletChoice::None } else { BulletChoice::Number(value.to_string()) };
                        shared.state.edit(cx, |s| s.set_bullets(choice.clone()))
                    },
                    cx,
                ),
                separator(),
                k.icon_button("para-outdent", "outdent", "Decrease List Level (Shift+Tab)", act(|s| s.step_level(-1)), cx),
                k.icon_button("para-indent", "indent", "Increase List Level (Tab)", act(|s| s.step_level(1)), cx),
                separator(),
                k.menu(
                    ("para-spacing", "line-spacing"), "", SMALL,
                    ["1.0", "1.15", "1.5", "2.0", "2.5", "3.0"].iter().map(|v| MenuOption::new("line-spacing", v, v)).collect(),
                    |shared, value, _, cx| {
                        if let Ok(m) = value.parse::<f64>() {
                            shared.state.edit(cx, |s| s.set_line_spacing(m))
                        }
                    },
                    cx,
                ),
            ]),
            row(vec![
                align_button("para-left", "align-left", "Align Left (Ctrl+L)", Align::Left, Action::AlignLeft),
                align_button("para-centre", "align-center", "Center (Ctrl+E)", Align::Centre, Action::AlignCentre),
                align_button("para-right", "align-right", "Align Right (Ctrl+R)", Align::Right, Action::AlignRight),
                align_button("para-justify", "align-justify", "Justify (Ctrl+J)", Align::Justify, Action::Justify),
                separator(),
                k.menu(
                    ("para-direction", "shape-text"), "", SMALL,
                    vec![
                        MenuOption::new("shape-text", "Horizontal", "horz"),
                        MenuOption::new("shape-text", "Rotate all text 90\u{b0}", "vert"),
                        MenuOption::new("shape-text", "Rotate all text 270\u{b0}", "vert270"),
                    ],
                    |shared, value, _, cx| shared.state.edit(cx, |s| s.set_text_direction(value)),
                    cx,
                ),
                k.menu(
                    ("para-columns", "layout"), "", SMALL,
                    vec![
                        MenuOption::new("layout", "One Column", "1"),
                        MenuOption::new("layout", "Two Columns", "2"),
                        MenuOption::new("layout", "Three Columns", "3"),
                    ],
                    |shared, value, _, cx| {
                        if let Ok(n) = value.parse() {
                            shared.state.edit(cx, |s| s.set_columns(n))
                        }
                    },
                    cx,
                ),
                k.menu(
                    ("para-anchor", "align-middle"), "", SMALL,
                    vec![
                        MenuOption::new("align-top", "Top", "t"),
                        MenuOption::new("align-middle", "Middle", "ctr"),
                        MenuOption::new("align-bottom", "Bottom", "b"),
                    ],
                    |shared, value, _, cx| {
                        let anchor = match value {
                            "t" => Anchor::Top,
                            "b" => Anchor::Bottom,
                            _ => Anchor::Middle,
                        };
                        shared.state.edit(cx, |s| s.set_anchor(anchor))
                    },
                    cx,
                ),
            ]),
        ]);

        let drawing = vec![
            shapes_menu(k, "home-shapes", "Shapes", cx),
            arrange_menu(k, cx),
            col(vec![
                k.menu(
                    ("home-fill", "fill-color"), "Shape Fill", SMALL.enabled(has_selection), colour_options("No Fill"),
                    |shared, value, _, cx| shared.state.edit(cx, |s| s.set_fill(parse_colour(value))),
                    cx,
                ),
                k.menu(
                    ("home-outline", "borders"), "Shape Outline", SMALL.enabled(has_selection), colour_options("No Outline"),
                    |shared, value, _, cx| shared.state.edit(cx, |s| s.set_outline(parse_colour(value), None)),
                    cx,
                ),
            ]),
        ];

        let editing = vec![col(vec![
            k.small("home-find", "find", "Find", true, key(Action::Find), cx),
            k.small("home-replace", "replace", "Replace", true, key(Action::Replace), cx),
            k.small("home-select-all", "select-all", "Select All", true, key(Action::SelectAll), cx),
        ])];

        vec![
            k.group("Clipboard", clipboard),
            k.group("Slides", slides),
            k.group("Font", vec![font]),
            k.group("Paragraph", vec![paragraph]),
            k.group("Drawing", drawing),
            k.group("Editing", editing),
        ]
    }

    fn insert_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let layouts = k.host.state.read(cx).layouts();
        let typing_or_selected = {
            let s = k.host.state.read(cx);
            !s.selected.is_empty() || s.editing.is_some()
        };
        let cx: &App = cx;
        vec![
            k.group("Slides", vec![layout_menu(k, "insert-new-slide", "New Slide", &layouts, true, cx)]),
            k.group("Tables", vec![k.big("insert-table", "tables", "Table", true, act(|s| s.dialog = Some(Dialog::InsertTable)), cx)]),
            k.group("Images", vec![k.big("insert-picture", "image", "Pictures", true, key(Action::InsertPicture), cx)]),
            k.group(
                "Illustrations",
                vec![
                    shapes_menu(k, "insert-shapes", "Shapes", cx),
                    k.menu(
                        ("insert-icons", "shapes"), "Icons", LARGE,
                        INSERT_ICONS.iter().map(|n| MenuOption::new(n, &n.replace('-', " "), n)).collect(),
                        |shared, value, _, cx| shared.state.edit(cx, |s| s.insert_icon(value)),
                        cx,
                    ),
                    k.menu(
                        ("insert-smartart", "outline-number"), "SmartArt", LARGE,
                        vec![
                            MenuOption::new("outline-number", "Vertical List", "list"),
                            MenuOption::new("next-over", "Basic Process", "process"),
                            MenuOption::new("history", "Basic Cycle", "cycle"),
                        ],
                        |shared, value, _, cx| shared.state.edit(cx, |s| s.insert_smartart(value, &["First", "Second", "Third", "Fourth"])),
                        cx,
                    ),
                    k.menu(
                        ("insert-chart", "report-custom"), "Chart", LARGE,
                        adk_core::chart::Kind::ALL.iter().map(|kd| MenuOption::new("report-custom", kd.label(), kd.label())).collect(),
                        |shared, value, _, cx| {
                            if let Some(kind) = adk_core::chart::Kind::ALL.into_iter().find(|kd| kd.label() == value) {
                                shared.state.edit(cx, |s| s.insert_chart(kind))
                            }
                        },
                        cx,
                    ),
                ],
            ),
            k.group(
                "Symbols",
                vec![k.menu(
                    ("insert-equation", "sigma"), "Equation", LARGE,
                    {
                        let mut o: Vec<MenuOption> = EQUATIONS.iter().map(|(name, eq)| MenuOption::new("sigma", &format!("{name}: {eq}"), eq)).collect();
                        o.push(MenuOption::separator());
                        o.push(MenuOption::new("sigma", "New Equation...", "new"));
                        o
                    },
                    |shared, value, _, cx| shared.state.edit(cx, |s| match value {
                        "new" => s.dialog = Some(Dialog::Equation),
                        eq => s.insert_equation(eq),
                    }),
                    cx,
                )],
            ),
            k.group(
                "Media",
                vec![k.big("insert-media", "next-over", "Video or Audio", true, act(|s| s.browse_picture(PictureFor::Insert)), cx)],
            ),
            k.group("Links", vec![k.big("insert-link", "link", "Link", typing_or_selected, key(Action::InsertLink), cx)]),
            k.group(
                "Text",
                vec![
                    k.big("insert-textbox", "shape-text", "Text Box", true, key(Action::InsertTextBox), cx),
                    k.big("insert-header", "page-break", "Header & Footer", true, act(|s| s.dialog = Some(Dialog::HeaderFooter)), cx),
                ],
            ),
        ]
    }

    fn design_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let current = k.host.state.read(cx).theme_name();
        let cx: &App = cx;
        let themes: Vec<AnyElement> = BUILT_IN
            .iter()
            .enumerate()
            .map(|(i, spec)| theme_tile(k, i, spec, spec.name == current, cx))
            .collect();
        let palette = adk_core::edit::theme_colours(&k.host.state.read(cx).pres, 0);
        let variants: Vec<AnyElement> = adk_core::edit::variants(palette)
            .into_iter()
            .enumerate()
            .map(|(i, colours)| {
                let strip = div()
                    .flex()
                    .w(px(64.0))
                    .h(px(40.0))
                    .border_1()
                    .border_color(cx.colours().line)
                    .bg(gpui::rgb(colours[1]))
                    .p(px(4.0))
                    .gap(px(2.0))
                    .items_end()
                    .children(colours[4..10].iter().map(|c| div().flex_1().h(px(14.0)).bg(gpui::rgb(*c))));
                let host = k.host.clone();
                div()
                    .id(("variant", i))
                    .rounded(px(3.0))
                    .p(px(2.0))
                    .hover(|d| d.bg(cx.colours().surface_3))
                    .child(strip)
                    .on_click(move |_, _, cx| host.state.edit(cx, |s| s.set_theme_colours(colours)))
                    .into_any_element()
            })
            .collect();
        let mut colour_menu: Vec<MenuOption> = BUILT_IN.iter().map(|spec| MenuOption::new("palette", spec.name, spec.name)).collect();
        colour_menu.push(MenuOption::separator());
        colour_menu.push(MenuOption::new("palette", "Customize Colors...", "custom"));
        let mut font_menu: Vec<MenuOption> = FONT_PAIRS.iter().map(|(a, b)| MenuOption::new("font", &format!("{a} / {b}"), &format!("{a},{b}"))).collect();
        font_menu.push(MenuOption::separator());
        font_menu.push(MenuOption::new("font", "Customize Fonts...", "custom"));
        vec![
            k.group("Themes", vec![row(themes)]),
            k.group(
                "Variants",
                vec![
                    row(variants),
                    col(vec![
                        k.menu(("design-colours", "palette"), "Colors", SMALL, colour_menu, |shared, value, _, cx| {
                            shared.state.edit(cx, |s| match value {
                                "custom" => s.dialog = Some(Dialog::CustomColours),
                                name => {
                                    if let Some(spec) = BUILT_IN.iter().find(|t| t.name == name) {
                                        s.set_theme_colours(spec.colours)
                                    }
                                }
                            })
                        }, cx),
                        k.menu(("design-fonts", "font"), "Fonts", SMALL, font_menu, |shared, value, _, cx| {
                            shared.state.edit(cx, |s| match value {
                                "custom" => s.dialog = Some(Dialog::CustomFonts),
                                pair => {
                                    let (a, b) = pair.split_once(',').unwrap_or((pair, pair));
                                    s.set_theme_fonts(a, b)
                                }
                            })
                        }, cx),
                    ]),
                ],
            ),
            k.group(
                "Customize",
                vec![
                    k.big("design-size", "scale", "Slide Size", true, act(|s| s.dialog = Some(Dialog::SlideSize)), cx),
                    k.menu(
                        ("design-background", "fill-color"), "Format Background", LARGE,
                        {
                            let mut o = colour_options("Reset Background");
                            o.push(MenuOption::separator());
                            for a in 1..=6 {
                                o.push(MenuOption::new("palette", &format!("Gradient, Accent {a}"), &format!("grad{a}")));
                            }
                            o.push(MenuOption::new("image", "Picture...", "picture"));
                            o.push(MenuOption::separator());
                            o.push(MenuOption::new("fill-color", "Apply Current to All", "all"));
                            o
                        },
                        |shared, value, _, cx| shared.state.edit(cx, |s| match value {
                            "all" => s.background_to_all(),
                            "picture" => s.browse_picture(PictureFor::Background { all: false }),
                            v if v.starts_with("grad") => s.set_background_gradient(v[4..].parse().unwrap_or(1), false),
                            v => s.set_background(parse_colour(v), false),
                        }),
                        cx,
                    ),
                ],
            ),
        ]
    }

    fn transitions_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = k.host.state.read(cx).transition().cloned();
        let kind = t.as_ref().map(|t| t.kind.clone()).unwrap_or_default();
        let cx: &App = cx;
        let tiles: Vec<AnyElement> = GALLERY
            .iter()
            .map(|(name, label)| {
                let on = kind == *name || (name.is_empty() && t.is_none());
                let value = name.to_string();
                k.check(transition_id(name), label, on, act(move |s| {
                    let value = value.clone();
                    s.set_transition(move |t| {
                        *t = if value.is_empty() {
                            None
                        } else {
                            let mut n = t.clone().unwrap_or_else(Transition::default);
                            n.kind = value.clone();
                            n.dir = None;
                            Some(n)
                        }
                    })
                }), cx)
            })
            .collect();
        let mut columns: Vec<AnyElement> = Vec::new();
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            columns.push(col(tiles.by_ref().take(3).collect()));
        }
        let has = t.is_some();
        let duration = t.as_ref().map(|t| t.duration()).unwrap_or(0);
        let on_click = t.as_ref().is_none_or(|t| t.on_click);
        let after = t.as_ref().and_then(|t| t.after_ms);
        vec![
            k.group("Transition to This Slide", vec![row(columns)]),
            k.group(
                "Effect Options",
                vec![k.menu(
                    ("trans-effect", "options"), "Effect Options", LARGE.enabled(has),
                    vec![
                        MenuOption::new("caret-left", "From Right", "l"),
                        MenuOption::new("caret-right", "From Left", "r"),
                        MenuOption::new("caret-up", "From Bottom", "u"),
                        MenuOption::new("caret-down", "From Top", "d"),
                        MenuOption::separator(),
                        MenuOption::new("x", "Default", ""),
                    ],
                    |shared, value, _, cx| {
                        let dir = (!value.is_empty()).then(|| value.to_string());
                        shared.state.edit(cx, |s| s.set_transition(|t| if let Some(t) = t { t.dir = dir.clone() }))
                    },
                    cx,
                )],
            ),
            k.group(
                "Timing",
                vec![col(vec![
                    k.menu(
                        ("trans-duration", "history"), format!("Duration: {:.2}s", duration as f64 / 1000.0), SMALL.enabled(has),
                        ["250", "500", "750", "1000", "1500", "2000", "3000"].iter().map(|v| MenuOption::new("history", &format!("{:.2} s", v.parse::<f64>().unwrap_or(0.0) / 1000.0), v)).collect(),
                        |shared, value, _, cx| {
                            let ms = value.parse().ok();
                            shared.state.edit(cx, |s| s.set_transition(|t| if let Some(t) = t { t.duration_ms = ms }))
                        },
                        cx,
                    ),
                    k.check("trans-click", "On Mouse Click", on_click, act(move |s| s.set_transition(|t| {
                        let mut n = t.clone().unwrap_or_default();
                        n.on_click = !on_click;
                        *t = Some(n);
                    })), cx),
                    k.menu(
                        ("trans-after", "history"), match after { Some(ms) => format!("After: {:.0}s", ms as f64 / 1000.0), None => "After: off".into() }, SMALL,
                        ["", "2000", "3000", "5000", "10000", "15000", "30000"].iter().map(|v| {
                            let label = if v.is_empty() { "Off".to_string() } else { format!("{} s", v.parse::<u32>().unwrap_or(0) / 1000) };
                            MenuOption::new("history", &label, v)
                        }).collect(),
                        |shared, value, _, cx| {
                            let ms: Option<u32> = value.parse().ok();
                            shared.state.edit(cx, |s| s.set_transition(|t| {
                                let mut n = t.clone().unwrap_or_default();
                                n.after_ms = ms;
                                *t = Some(n);
                            }))
                        },
                        cx,
                    ),
                ]), k.big("trans-all", "check", "Apply To All", has, act(|s| s.transition_to_all()), cx)],
            ),
        ]
    }

    fn show_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hidden = k.host.state.read(cx).current().is_some_and(|s| s.hidden);
        let presenter_pref = k.host.state.read(cx).prefs.use_presenter_view;
        let cx: &App = cx;
        vec![
            k.group(
                "Start Slide Show",
                vec![
                    k.big("show-start", "next-over", "From Beginning", true, key(Action::StartShow), cx),
                    k.big("show-current", "caret-right", "From Current Slide", true, key(Action::StartFromCurrent), cx),
                ],
            ),
            k.group(
                "Set Up",
                vec![
                    k.big("show-hide", if hidden { "eye" } else { "eye-off" }, if hidden { "Unhide Slide" } else { "Hide Slide" }, true, act(|s| {
                        let i = s.slide;
                        s.toggle_hidden(i)
                    }), cx),
                    k.big("show-rehearse", "history", "Rehearse Timings", true, act(|s| s.rehearse()), cx),
                ],
            ),
            k.group(
                "Monitors",
                vec![
                    k.big("show-presenter", "notes", "Presenter View", true, act(|s| {
                        let from = s.slide;
                        s.start_show_as(from, crate::state::ShowMode::Presenter)
                    }), cx),
                    col(vec![k.check("show-use-presenter", "Use Presenter View", presenter_pref, act(|s| s.prefs.use_presenter_view = !s.prefs.use_presenter_view), cx)]),
                ],
            ),
        ]
    }

    fn animations_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use adk_core::timing::{Class, Direction, PathKind, Preset, Start};
        let (seq, focused, selected, painting, shapes) = {
            let s = k.host.state.read(cx);
            let shapes: Vec<(u32, String)> = s.current().map(|sl| sl.tree.iter().filter_map(|sh| sh.nv().map(|nv| (nv.id, nv.name.clone()))).collect()).unwrap_or_default();
            (s.animations(), s.focused_animation(), !s.selected.is_empty(), s.anim_painter.is_some(), shapes)
        };
        let cx: &App = cx;
        let effect = focused.and_then(|i| seq.get(i).cloned());
        let gallery = |id: &'static str, glyph: &'static str, label: &'static str, class: Class, list: &[Preset]| {
            k.menu(
                (id, glyph), label, LARGE.enabled(selected),
                list.iter().map(|p| MenuOption::new(glyph, p.label(), p.label())).collect(),
                move |shared, value, _, cx| {
                    if let Some(p) = Preset::by_label(class, value) {
                        shared.state.edit(cx, |s| s.add_animation(p))
                    }
                },
                cx,
            )
        };
        let names: Vec<MenuOption> = {
            let s = k.host.state.read(cx);
            seq.iter()
                .enumerate()
                .map(|(i, e)| {
                    let name = s.current().and_then(|sl| sl.shape(e.shape)).and_then(|sh| sh.nv()).map(|nv| nv.name.clone()).unwrap_or_else(|| format!("Shape {}", e.shape));
                    let class = e.preset.class().label();
                    let when = match e.trigger {
                        Some(t) => format!("on click of {}", s.current().and_then(|sl| sl.shape(t)).and_then(|sh| sh.nv()).map_or_else(|| format!("Shape {t}"), |nv| nv.name.clone())),
                        None => e.start.label().to_string(),
                    };
                    let label = if e.preset == Preset::Path { format!("{}. {}: {} ({})", i + 1, class, name, when) } else { format!("{}. {} {}: {} ({})", i + 1, class, e.preset.label(), name, when) };
                    MenuOption::new("next-over", &label, &i.to_string()).checked(Some(i) == focused)
                })
                .collect()
        };
        let mut order = names.clone();
        if !order.is_empty() {
            order.push(MenuOption::separator());
            order.push(MenuOption::new("trash", "Remove the Picked Effect", "remove"));
            order.push(MenuOption::new("trash", "Remove All on This Slide", "all"));
        }
        let trigger_options: Vec<MenuOption> = {
            let mut list = vec![MenuOption::new("next-over", "On Click Sequence", "none").checked(effect.as_ref().is_some_and(|e| e.trigger.is_none()))];
            list.push(MenuOption::separator());
            for (id, name) in &shapes {
                let mine = effect.as_ref().and_then(|e| e.trigger) == Some(*id);
                list.push(MenuOption::new("link", &format!("On Click of {name}"), &id.to_string()).checked(mine));
            }
            list
        };
        vec![
            k.group("Preview", vec![k.big("anim-preview", "next-over", "Preview", !seq.is_empty(), act(|s| {
                let i = s.slide;
                s.start_show_as(i, crate::state::ShowMode::Reading)
            }), cx)]),
            k.group(
                "Animation",
                vec![
                    gallery("anim-entrance", "plus", "Entrance", Class::Entrance, &Preset::ENTRANCE),
                    gallery("anim-emphasis", "palette", "Emphasis", Class::Emphasis, &Preset::EMPHASIS),
                    gallery("anim-exit", "x", "Exit", Class::Exit, &Preset::EXIT),
                    k.menu(
                        ("anim-path", "caret-right"), "Motion Paths", LARGE.enabled(selected),
                        PathKind::ALL.iter().map(|p| MenuOption::new("caret-right", p.label(), p.label())).collect(),
                        |shared, value, _, cx| {
                            if let Some(kind) = PathKind::by_label(value) {
                                shared.state.edit(cx, |s| s.add_path_animation(kind))
                            }
                        },
                        cx,
                    ),
                    k.menu(
                        ("anim-options", "settings"), "Effect Options",
                        LARGE.enabled(effect.as_ref().is_some_and(|e| e.has_direction() || e.preset == Preset::Path)),
                        match &effect {
                            Some(e) if e.preset == Preset::Path => vec![MenuOption::new("history", "Reverse Path Direction", "reverse")],
                            Some(e) => Direction::ALL.iter().map(|d| MenuOption::new("caret-right", d.label(), d.label()).checked(e.direction == *d)).collect(),
                            None => Vec::new(),
                        },
                        |shared, value, _, cx| shared.state.edit(cx, |s| s.set_effect_option(value)),
                        cx,
                    ),
                ],
            ),
            k.group(
                "Advanced Animation",
                vec![
                k.menu(
                    ("anim-trigger", "link"), "Trigger", LARGE.enabled(effect.is_some()),
                    trigger_options,
                    |shared, value, _, cx| {
                        let shape = value.parse::<u32>().ok();
                        shared.state.edit(cx, |s| s.set_animation_trigger(shape))
                    },
                    cx,
                ),
                k.big("anim-painter", "format-painter", if painting { "Animation Painter (on)" } else { "Animation Painter" }, selected || painting, act(|s| s.pick_up_animations()), cx),
                k.menu(
                    ("anim-pane", "outline-number"), format!("Animation Order ({})", seq.len()), LARGE.enabled(!seq.is_empty()),
                    order,
                    |shared, value, _, cx| shared.state.edit(cx, |s| match value {
                        "remove" => s.remove_animation(None),
                        "all" => {
                            let n = s.animations().len();
                            for _ in 0..n {
                                s.remove_animation(Some(0));
                            }
                        }
                        v => s.anim_focus = v.parse().ok(),
                    }),
                    cx,
                ),
                ],
            ),
            k.group(
                "Timing",
                vec![
                    col(vec![
                        k.menu(
                            ("anim-start", "caret-right"), format!("Start: {}", effect.as_ref().map_or("", |e| e.start.label())), SMALL.enabled(effect.is_some()),
                            [Start::OnClick, Start::WithPrevious, Start::AfterPrevious].iter().map(|st| MenuOption::new("caret-right", st.label(), st.label())).collect(),
                            |shared, value, _, cx| {
                                let start = match value {
                                    "With Previous" => Start::WithPrevious,
                                    "After Previous" => Start::AfterPrevious,
                                    _ => Start::OnClick,
                                };
                                shared.state.edit(cx, |s| s.change_focused_animation("Animation Start", |e| e.start = start))
                            },
                            cx,
                        ),
                        k.menu(
                            ("anim-duration", "history"), format!("Duration: {:.2} s", effect.as_ref().map_or(0.0, |e| f64::from(e.duration_ms) / 1000.0)), SMALL.enabled(effect.is_some()),
                            ["0.25", "0.5", "0.75", "1.0", "1.5", "2.0", "3.0", "5.0"].iter().map(|v| MenuOption::new("history", &format!("{v} s"), v)).collect(),
                            |shared, value, _, cx| {
                                if let Ok(sec) = value.parse::<f64>() {
                                    shared.state.edit(cx, |s| s.change_focused_animation("Animation Duration", |e| e.duration_ms = (sec * 1000.0) as u32))
                                }
                            },
                            cx,
                        ),
                        k.menu(
                            ("anim-delay", "history"), format!("Delay: {:.2} s", effect.as_ref().map_or(0.0, |e| f64::from(e.delay_ms) / 1000.0)), SMALL.enabled(effect.is_some()),
                            ["0", "0.25", "0.5", "1.0", "2.0", "5.0"].iter().map(|v| MenuOption::new("history", &format!("{v} s"), v)).collect(),
                            |shared, value, _, cx| {
                                if let Ok(sec) = value.parse::<f64>() {
                                    shared.state.edit(cx, |s| s.change_focused_animation("Animation Delay", |e| e.delay_ms = (sec * 1000.0) as u32))
                                }
                            },
                            cx,
                        ),
                    ]),
                    col(vec![
                        k.small("anim-earlier", "caret-up", "Move Earlier", effect.is_some(), act(|s| s.move_animation(true)), cx),
                        k.small("anim-later", "caret-down", "Move Later", effect.is_some(), act(|s| s.move_animation(false)), cx),
                        k.small("anim-remove", "trash", "Remove", effect.is_some(), act(|s| s.remove_animation(None)), cx),
                    ]),
                ],
            ),
        ]
    }

    fn review_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (checking, comments, show_comments) = {
            let s = k.host.state.read(cx);
            (s.prefs.check_spelling, s.comments().len(), s.show_comments)
        };
        let cx: &App = cx;
        vec![
            k.group(
                "Proofing",
                vec![
                    k.big("review-spelling", "check", "Spelling", true, act(|s| s.next_misspelling()), cx),
                    col(vec![k.check("review-as-you-type", "Check as You Type", checking, act(|s| s.prefs.check_spelling = !s.prefs.check_spelling), cx)]),
                ],
            ),
            k.group(
                "Comments",
                vec![
                    k.big("review-new-comment", "plus", "New Comment", true, act(|s| s.dialog = Some(Dialog::Comment(None))), cx),
                    col(vec![
                        k.small("review-delete-comment", "trash", "Delete", comments > 0, act(|s| s.delete_comment(None)), cx),
                        k.small("review-previous-comment", "caret-up", "Previous", true, act(|s| s.step_comment(false)), cx),
                        k.small("review-next-comment", "caret-down", "Next", true, act(|s| s.step_comment(true)), cx),
                    ]),
                    k.big("review-show-comments", "notes", if show_comments { "Show Comments (on)" } else { "Show Comments" }, true, act(|s| s.show_comments = !s.show_comments), cx),
                ],
            ),
        ]
    }

    fn view_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (view, notes, zoom, ruler, grid, guides, snap) = {
            let s = k.host.state.read(cx);
            (s.view, s.show_notes, s.zoom_percent(), s.prefs.show_ruler, s.prefs.show_grid, s.prefs.show_guides, s.prefs.snap_to_grid)
        };
        let master_view = k.host.state.read(cx).pres.master_view;
        let master_layout = matches!(k.host.state.read(cx).master_page(), Some(adk_core::master::MasterPage::Layout(..)));
        let cx: &App = cx;
        vec![
            k.group(
                "Presentation Views",
                vec![
                    k.big("view-normal", "layout", if view == View::Normal { "Normal (on)" } else { "Normal" }, true, act(|s| s.view = View::Normal), cx),
                    k.big("view-sorter", "arrange-all", "Slide Sorter", true, act(|s| {
                        s.commit_typing();
                        s.view = View::Sorter
                    }), cx),
                    k.big("view-outline", "outline", if view == View::Outline { "Outline View (on)" } else { "Outline View" }, true, act(|s| {
                        s.commit_typing();
                        s.view = View::Outline
                    }), cx),
                    k.big("view-master", "layout", if master_view { "Close Master View" } else { "Slide Master" }, true, act(move |s| {
                        if s.pres.master_view {
                            s.close_master_view()
                        } else {
                            s.open_master_view()
                        }
                    }), cx),
                    k.big("view-notes-page", "notes", if view == View::NotesPage { "Notes Page (on)" } else { "Notes Page" }, true, act(|s| {
                        s.commit_typing();
                        s.view = View::NotesPage
                    }), cx),
                    k.big("view-reading", "eye", "Reading View", true, act(|s| {
                        let from = s.slide;
                        s.start_show_as(from, crate::state::ShowMode::Reading)
                    }), cx),
                ],
            ),
            k.group(
                "Edit Master",
                vec![
                    k.big("master-insert-layout", "add-to-timeline", "Insert Layout", master_view, act(|s| s.insert_layout()), cx),
                    col(vec![
                        k.small("master-rename-layout", "text-styles", "Rename", master_layout, act(|s| s.dialog = Some(Dialog::RenameLayout)), cx),
                        k.small("master-delete-layout", "trash", "Delete", master_layout, act(|s| s.delete_layout()), cx),
                    ]),
                ],
            ),
            k.group(
                "Show",
                vec![
                    col(vec![
                        k.check("view-ruler", "Ruler", ruler, act(|s| s.prefs.show_ruler = !s.prefs.show_ruler), cx),
                        k.check("view-grid", "Gridlines", grid, act(|s| s.prefs.show_grid = !s.prefs.show_grid), cx),
                        k.check("view-guides", "Guides", guides, act(|s| s.prefs.show_guides = !s.prefs.show_guides), cx),
                    ]),
                    col(vec![
                        k.check("view-notes", "Notes", notes, act(|s| s.show_notes = !s.show_notes), cx),
                        k.check("view-snap", "Snap to Grid", snap, act(|s| s.prefs.snap_to_grid = !s.prefs.snap_to_grid), cx),
                    ]),
                ],
            ),
            k.group(
                "Zoom",
                vec![
                    k.menu(
                        ("view-zoom", "zoom-in"), format!("Zoom {zoom}%"), LARGE,
                        crate::state::ZOOM_STEPS.iter().map(|z| MenuOption::new("zoom-in", &format!("{z}%"), &z.to_string()).checked(*z == zoom)).collect(),
                        |shared, value, _, cx| {
                            if let Ok(z) = value.parse() {
                                shared.state.edit(cx, |s| s.zoom = Some(z))
                            }
                        },
                        cx,
                    ),
                    k.big("view-fit", "scale", "Fit to Window", true, key(Action::FitToWindow), cx),
                ],
            ),
        ]
    }

    fn help_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cx: &App = cx;
        vec![k.group(
            "Help",
            vec![
                k.big("help-support", "support", "Support", true, act(|s| s.show_support()), cx),
                k.big("help-keys", "settings", "Keyboard Shortcuts", true, act(|s| {
                    s.options_page = crate::state::OptionsPage::Keyboard;
                    s.backstage = Some(BackstagePage::Options)
                }), cx),
                k.big("help-about", "badge-info", "About", true, act(|s| s.backstage = Some(BackstagePage::About)), cx),
            ],
        )]
    }

    fn shape_format_tab(&self, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (count, groups) = {
            let s = k.host.state.read(cx);
            let shapes = s.selected_shapes();
            (shapes.len(), shapes.iter().any(|sh| matches!(sh, adk_core::shape::Shape::Group(_))))
        };
        let chart = k.host.state.read(cx).selected_chart();
        let cx: &App = cx;
        let edit_shape = k.menu(
            ("fmt-edit-shape", "shapes"), "Change Shape", SMALL,
            SHAPES.iter().map(|(p, n)| MenuOption::new("shapes", n, p)).collect(),
            |shared, value, _, cx| shared.state.edit(cx, |s| s.change_geometry(value)),
            cx,
        );
        let mut tabs = Vec::new();
        if let Some(id) = chart {
            tabs.push(k.group(
                "Chart",
                vec![
                    k.big("chart-data", "tables", "Edit Data", true, act(move |s| s.dialog = Some(Dialog::ChartData(id))), cx),
                    k.menu(
                        ("chart-type", "report-custom"), "Change Chart Type", LARGE,
                        adk_core::chart::Kind::ALL.iter().map(|kd| MenuOption::new("report-custom", kd.label(), kd.label())).collect(),
                        move |shared, value, _, cx| {
                            if let Some(kind) = adk_core::chart::Kind::ALL.into_iter().find(|kd| kd.label() == value) {
                                shared.state.edit(cx, |s| s.set_chart(id, Some(kind), None))
                            }
                        },
                        cx,
                    ),
                ],
            ));
        }
        tabs.extend([
            k.group("Insert Shapes", vec![shapes_menu(k, "fmt-shapes", "Shapes", cx), col(vec![edit_shape, k.small("fmt-textbox", "shape-text", "Text Box", true, key(Action::InsertTextBox), cx)])]),
            k.group(
                "Shape Styles",
                vec![col(vec![
                    k.menu(("fmt-fill", "fill-color"), "Shape Fill", SMALL, colour_options("No Fill"),
                        |shared, value, _, cx| shared.state.edit(cx, |s| s.set_fill(parse_colour(value))), cx),
                    k.menu(("fmt-outline", "borders"), "Shape Outline", SMALL, colour_options("No Outline"),
                        |shared, value, _, cx| shared.state.edit(cx, |s| s.set_outline(parse_colour(value), None)), cx),
                    k.menu(("fmt-weight", "line-spacing"), "Weight", SMALL,
                        ["0.25", "0.5", "0.75", "1", "1.5", "2.25", "3", "4.5", "6"].iter().map(|w| MenuOption::new("line-spacing", &format!("{w} pt"), w)).collect(),
                        |shared, value, _, cx| {
                            if let Ok(w) = value.parse() {
                                shared.state.edit(cx, |s| s.set_outline_width(w))
                            }
                        }, cx),
                ]), col(vec![
                    k.menu(("fmt-quick", "palette"), "Quick Styles", SMALL.enabled(count > 0),
                        {
                            let mut o = Vec::new();
                            for (style, name) in [(0, "Colored Fill"), (1, "Colored Outline"), (2, "Intense Effect")] {
                                for a in 1..=6 {
                                    o.push(MenuOption::new("palette", &format!("{name}, Accent {a}"), &format!("{style}{a}")));
                                }
                            }
                            o
                        },
                        |shared, value, _, cx| {
                            let mut c = value.chars().filter_map(|c| c.to_digit(10));
                            if let (Some(style), Some(accent)) = (c.next(), c.next()) {
                                shared.state.edit(cx, |s| s.quick_style(style as u8, accent as u8))
                            }
                        }, cx),
                    k.menu(("fmt-gradient", "fill-color"), "Gradient", SMALL.enabled(count > 0),
                        {
                            let mut o = Vec::new();
                            for a in 1..=6 {
                                o.push(MenuOption::new("fill-color", &format!("Linear Down, Accent {a}"), &format!("{a}:90")));
                                o.push(MenuOption::new("fill-color", &format!("Linear Right, Accent {a}"), &format!("{a}:0")));
                            }
                            o.push(MenuOption::separator());
                            o.push(MenuOption::new("image", "Picture...", "picture"));
                            o
                        },
                        |shared, value, _, cx| {
                            if value == "picture" {
                                shared.state.edit(cx, |s| s.browse_picture(PictureFor::ShapeFill));
                            } else if let Some((a, ang)) = value.split_once(':') {
                                let (a, ang) = (a.parse().unwrap_or(1), ang.parse().unwrap_or(90));
                                shared.state.edit(cx, |s| s.set_gradient_fill(a, ang))
                            }
                        }, cx),
                    k.menu(("fmt-effects", "shapes"), "Shape Effects", SMALL.enabled(count > 0),
                        vec![
                            MenuOption::new("x", "No Effect", "none"),
                            MenuOption::new("shapes", "Shadow", "shadow"),
                            MenuOption::new("shapes", "Glow", "glow"),
                            MenuOption::new("shapes", "Soft Edges", "soft"),
                        ],
                        |shared, value, _, cx| {
                            let effect = match value {
                                "shadow" => Effect::Shadow,
                                "glow" => Effect::Glow,
                                "soft" => Effect::SoftEdges,
                                _ => Effect::None,
                            };
                            shared.state.edit(cx, |s| s.set_effect(effect))
                        }, cx),
                ])],
            ),
            k.group(
                "Accessibility",
                vec![k.big("fmt-alt", "tag", "Alt Text", count == 1, act(|s| s.dialog = Some(Dialog::AltText)), cx)],
            ),
            k.group(
                "Arrange",
                vec![
                    col(vec![
                        k.small("fmt-forward", "caret-up", "Bring Forward", true, act(|s| s.reorder(Order::Forward)), cx),
                        k.small("fmt-backward", "caret-down", "Send Backward", true, act(|s| s.reorder(Order::Backward)), cx),
                        k.small("fmt-front", "move", "Bring to Front", true, act(|s| s.reorder(Order::Front)), cx),
                    ]),
                    col(vec![
                        k.small("fmt-back", "move", "Send to Back", true, act(|s| s.reorder(Order::Back)), cx),
                        k.small("fmt-group", "group-by", "Group", count >= 2, key(Action::Group), cx),
                        k.small("fmt-ungroup", "group-by", "Ungroup", groups, key(Action::Ungroup), cx),
                    ]),
                    col(vec![align_menu(k, cx), rotate_menu(k, cx)]),
                ],
            ),
            k.group(
                "Size",
                vec![col(vec![
                    k.small("fmt-size", "scale", "Size and Position...", count == 1, act(|s| s.dialog = Some(Dialog::ShapeSize)), cx),
                ])],
            ),
        ]);
        tabs
    }
}

fn transition_id(name: &str) -> &'static str {
    // Ids must be static; the gallery is fixed, so the index names it.
    const IDS: [&str; 14] = [
        "trans-0", "trans-1", "trans-2", "trans-3", "trans-4", "trans-5", "trans-6", "trans-7", "trans-8", "trans-9",
        "trans-10", "trans-11", "trans-12", "trans-13",
    ];
    GALLERY.iter().position(|(n, _)| *n == name).map_or("trans-x", |i| IDS[i])
}

/// New Slide (`add`) or Layout: the layouts, by name.
fn layout_menu(k: &Kit, id: &'static str, caption: &str, layouts: &[(adk_core::LayoutRef, String)], add: bool, cx: &App) -> AnyElement {
    let options = layouts
        .iter()
        .map(|(l, name)| MenuOption::new("layout", name, &format!("{}:{}", l.master, l.layout)))
        .collect();
    let fit = if add { LARGE } else { SMALL };
    k.menu(
        (id, if add { "plus" } else { "layout" }), caption.to_string(), fit, options,
        move |shared, value, _, cx| {
            let mut parts = value.split(':').filter_map(|p| p.parse::<usize>().ok());
            if let (Some(master), Some(layout)) = (parts.next(), parts.next()) {
                let l = adk_core::LayoutRef { master, layout };
                shared.state.edit(cx, |s| if add { s.new_slide(Some(l)) } else { s.set_layout(l) });
            }
        },
        cx,
    )
}

fn shapes_menu(k: &Kit, id: &'static str, caption: &str, cx: &App) -> AnyElement {
    k.menu(
        (id, "shapes"), caption.to_string(), LARGE,
        SHAPES.iter().map(|(p, n)| MenuOption::new("shapes", n, p)).collect(),
        |shared, value, _, cx| {
            let name = SHAPES.iter().find(|(p, _)| *p == value).map_or("Shape", |(_, n)| n);
            shared.state.edit(cx, |s| s.insert_shape(value, name))
        },
        cx,
    )
}

fn arrange_menu(k: &Kit, cx: &App) -> AnyElement {
    k.menu(
        ("home-arrange", "arrange-all"), "Arrange", LARGE,
        vec![
            MenuOption::new("move", "Bring to Front", "front"),
            MenuOption::new("move", "Send to Back", "back"),
            MenuOption::new("caret-up", "Bring Forward", "forward"),
            MenuOption::new("caret-down", "Send Backward", "backward"),
            MenuOption::separator(),
            MenuOption::new("group-by", "Group", "group"),
            MenuOption::new("group-by", "Ungroup", "ungroup"),
            MenuOption::separator(),
            MenuOption::new("align-left", "Align Left", "left"),
            MenuOption::new("align-center", "Align Center", "centre"),
            MenuOption::new("align-right", "Align Right", "right"),
            MenuOption::new("align-top", "Align Top", "top"),
            MenuOption::new("align-middle", "Align Middle", "middle"),
            MenuOption::new("align-bottom", "Align Bottom", "bottom"),
            MenuOption::new("arrange-all", "Distribute Horizontally", "dist-h"),
            MenuOption::new("arrange-all", "Distribute Vertically", "dist-v"),
        ],
        |shared, value, _, cx| shared.state.edit(cx, |s| arrange(s, value)),
        cx,
    )
}

fn align_menu(k: &Kit, cx: &App) -> AnyElement {
    k.menu(
        ("fmt-align", "align-left"), "Align", SMALL,
        vec![
            MenuOption::new("align-left", "Align Left", "left"),
            MenuOption::new("align-center", "Align Center", "centre"),
            MenuOption::new("align-right", "Align Right", "right"),
            MenuOption::separator(),
            MenuOption::new("align-top", "Align Top", "top"),
            MenuOption::new("align-middle", "Align Middle", "middle"),
            MenuOption::new("align-bottom", "Align Bottom", "bottom"),
            MenuOption::separator(),
            MenuOption::new("arrange-all", "Distribute Horizontally", "dist-h"),
            MenuOption::new("arrange-all", "Distribute Vertically", "dist-v"),
        ],
        |shared, value, _, cx| shared.state.edit(cx, |s| arrange(s, value)),
        cx,
    )
}

fn rotate_menu(k: &Kit, cx: &App) -> AnyElement {
    k.menu(
        ("fmt-rotate", "history"), "Rotate", SMALL,
        vec![
            MenuOption::new("redo", "Rotate Right 90\u{b0}", "right"),
            MenuOption::new("undo", "Rotate Left 90\u{b0}", "left"),
            MenuOption::new("swap", "Flip Vertical", "flip-v"),
            MenuOption::new("swap", "Flip Horizontal", "flip-h"),
        ],
        |shared, value, _, cx| shared.state.edit(cx, |s| match value {
            "right" => s.rotate(90),
            "left" => s.rotate(-90),
            "flip-v" => s.flip(false),
            _ => s.flip(true),
        }),
        cx,
    )
}

/// The Arrange and Align commands, by the value their menus pick.
pub fn arrange(s: &mut AppState, value: &str) {
    match value {
        "front" => s.reorder(Order::Front),
        "back" => s.reorder(Order::Back),
        "forward" => s.reorder(Order::Forward),
        "backward" => s.reorder(Order::Backward),
        "group" => s.group(),
        "ungroup" => s.ungroup(),
        "left" => s.align(AlignTo::Left),
        "centre" => s.align(AlignTo::Centre),
        "right" => s.align(AlignTo::Right),
        "top" => s.align(AlignTo::Top),
        "middle" => s.align(AlignTo::Middle),
        "bottom" => s.align(AlignTo::Bottom),
        "dist-h" => s.distribute(true),
        "dist-v" => s.distribute(false),
        _ => {}
    }
}

/// One theme in the Design tab's gallery: its colours as a strip, its name
/// under them.
/// Font pairs Design > Fonts offers: heading, body. Fonts free systems carry.
const FONT_PAIRS: [(&str, &str); 6] = [
    ("Liberation Sans", "Liberation Sans"),
    ("Liberation Serif", "Liberation Sans"),
    ("DejaVu Serif", "DejaVu Sans"),
    ("Noto Serif", "Noto Sans"),
    ("Cantarell", "Cantarell"),
    ("Liberation Sans Narrow", "Liberation Serif"),
];

/// The icons Insert > Icons offers, from the icon set.
const INSERT_ICONS: [&str; 24] = [
    "home", "globe", "calendar", "cloud", "share", "dashboard", "milestone", "deliverable", "team-planner", "account", "training", "support",
    "feedback", "warning", "info-circle", "check", "search", "settings", "printer", "folder", "image", "link", "tag", "currency",
];

/// Equations Insert > Equation offers, in Unicode linear form.
const EQUATIONS: [(&str, &str); 6] = [
    ("Pythagoras", "a² + b² = c²"),
    ("Quadratic formula", "x = (−b ± √(b² − 4ac)) / 2a"),
    ("Area of a circle", "A = πr²"),
    ("Sum of 1 to n", "∑ₖ₌₁ⁿ k = n(n + 1) / 2"),
    ("Euler's identity", "e^(iπ) + 1 = 0"),
    ("Mass and energy", "E = mc²"),
];

fn theme_tile(k: &Kit, index: usize, spec: &adk_core::theme::ThemeSpec, on: bool, cx: &App) -> AnyElement {
    let c = k.c;
    let state = k.host.state.clone();
    let swatch = |rgb: u32| div().flex_1().h_full().bg(gpui::rgb(rgb));
    const IDS: [&str; 4] = ["theme-0", "theme-1", "theme-2", "theme-3"];
    let _ = cx;
    div()
        .id(IDS[index.min(3)])
        .w(px(84.0))
        .h(px(62.0))
        .flex()
        .flex_col()
        .rounded(px(3.0))
        .border_1()
        .border_color(if on { c.accent } else { c.line })
        .when(on, |d| d.border_2())
        .overflow_hidden()
        .hover(move |s| s.border_color(c.accent_bright))
        .tooltip(alterion_shell::controls::Tooltip::text(spec.name))
        .on_click(move |_, _, cx| state.edit(cx, |s| s.apply_theme(index)))
        .child(
            div()
                .flex_1()
                .bg(gpui::rgb(spec.colours[1]))
                .p(px(5.0))
                .flex()
                .flex_col()
                .justify_end()
                .child(div().text_size(px(13.0)).font_family(SharedString::from(spec.major)).text_color(gpui::rgb(spec.colours[0])).child("Aa")),
        )
        .child(div().h(px(8.0)).flex().children((4..10).map(|i| swatch(spec.colours[i]))))
        .child(div().h(px(14.0)).px(px(4.0)).text_size(px(10.0)).bg(c.surface_2).text_color(c.ink_soft).child(spec.name))
        .into_any_element()
}

impl Render for Ribbon {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alterion_shell::ribbon::render(self, cx)
    }
}

impl RibbonView for Ribbon {
    type Host = Shared;

    fn host(&self) -> &Shared {
        &self.shared
    }

    fn frame(&mut self) -> &mut RibbonFrame {
        &mut self.frame
    }

    fn frame_ref(&self) -> &RibbonFrame {
        &self.frame
    }

    fn groups(&mut self, tab: RibbonTab, k: &Kit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match tab {
            RibbonTab::Home => self.home_tab(k, cx),
            RibbonTab::Insert => self.insert_tab(k, cx),
            RibbonTab::Design => self.design_tab(k, cx),
            RibbonTab::Transitions => self.transitions_tab(k, cx),
            RibbonTab::Animations => self.animations_tab(k, cx),
            RibbonTab::Review => self.review_tab(k, cx),
            RibbonTab::SlideShow => self.show_tab(k, cx),
            RibbonTab::View => self.view_tab(k, cx),
            RibbonTab::Help => self.help_tab(k, cx),
            RibbonTab::ShapeFormat => self.shape_format_tab(k, cx),
        }
    }

    fn something_open(&self, cx: &App) -> bool {
        self.family.read(cx).is_open() || self.size.read(cx).is_open()
    }
}

impl RibbonHost for Shared {
    type Tab = RibbonTab;

    fn tabs(&self) -> &'static [RibbonTab] {
        &RibbonTab::ORDER
    }

    fn label(&self, tab: RibbonTab) -> &'static str {
        tab.label()
    }

    fn current(&self, cx: &App) -> RibbonTab {
        let s = self.state.read(cx);
        // The contextual tab goes when what it formats does.
        if s.tab == RibbonTab::ShapeFormat && s.selected.is_empty() { RibbonTab::Home } else { s.tab }
    }

    fn select(&self, tab: RibbonTab, cx: &mut App) {
        self.state.edit(cx, |s| s.tab = tab);
    }

    fn collapsed(&self, cx: &App) -> bool {
        self.state.read(cx).ribbon_collapsed
    }

    fn set_collapsed(&self, collapsed: bool, cx: &mut App) {
        self.state.edit(cx, |s| s.ribbon_collapsed = collapsed);
    }

    fn open_file_menu(&self, cx: &mut App) {
        self.state.edit(cx, |s| {
            s.commit_typing();
            s.backstage = Some(BackstagePage::Info)
        });
    }

    fn contextual(&self) -> Option<RibbonTab> {
        Some(RibbonTab::ShapeFormat)
    }

    fn contextual_banner(&self, cx: &App) -> Option<SharedString> {
        (!self.state.read(cx).selected.is_empty()).then(|| SharedString::from("Shape"))
    }
}
