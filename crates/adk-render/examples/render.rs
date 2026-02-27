//! Draw every slide of a deck to PNG, for checking the renderer by eye:
//! `cargo run -p adk-render --example render -- deck.pptx out-dir [width]`.
//! With no deck (`-`), a blank deck with some sample content is drawn.

use adk_core::shape::{Xfrm, new_preset, new_text_box};

fn sample() -> adk_core::Presentation {
    let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
    {
        let s = pres.slide_mut(0).unwrap();
        s.tree[0].text_or_new().unwrap().set_plain_text("Quarterly review");
        s.tree[1].text_or_new().unwrap().set_plain_text("Alterion Open Deck sample");
    }
    let layout = pres.layouts()[1].0;
    let i = pres.add_slide(layout, Some(0)).unwrap();
    {
        let s = pres.slide_mut(i).unwrap();
        s.tree[0].text_or_new().unwrap().set_plain_text("Agenda");
        s.tree[1].text_or_new().unwrap().set_plain_text("Where we are\nWhat changed this quarter, in some detail so the line has to wrap across the box\nWhat comes next");
        s.tree.push(new_preset(10, "roundRect", "Rounded Rectangle", Xfrm::new(8_000_000, 4_800_000, 2_400_000, 1_200_000)));
        s.tree.last_mut().unwrap().text_or_new().unwrap().set_plain_text("Shape text");
        s.tree.push(new_text_box(11, Xfrm::new(700_000, 6_000_000, 6_000_000, 400_000)));
        s.tree.last_mut().unwrap().text_or_new().unwrap().set_plain_text("A text box");
        s.tree.push(adk_core::edit::new_table(12, 3, 3, Xfrm::new(700_000, 4_600_000, 6_000_000, 1_000_000)));
    }
    pres
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pres = match args.first().map(String::as_str) {
        Some("-") | None => sample(),
        Some(path) => adk_core::pptx::read(&std::fs::read(path).expect("read the deck")).expect("a deck"),
    };
    let out = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
    let width: f64 = args.get(2).and_then(|w| w.parse().ok()).unwrap_or(960.0);
    std::fs::create_dir_all(&out).unwrap();
    for i in 0..pres.slides.len() {
        let (svg, _) = adk_render::svg::slide(&pres, i, &adk_render::Options { width: Some(width), editing: true, ..Default::default() }).unwrap();
        std::fs::write(out.join(format!("slide{}.svg", i + 1)), &svg).unwrap();
        let picture = adk_render::raster::draw(&svg).unwrap();
        std::fs::write(out.join(format!("slide{}.png", i + 1)), picture.png().unwrap()).unwrap();
    }
    std::fs::write(out.join("deck.pdf"), adk_render::pdf::write(&pres, &adk_render::pdf::Setup::default())).unwrap();
    println!("{} slides", pres.slides.len());
}
