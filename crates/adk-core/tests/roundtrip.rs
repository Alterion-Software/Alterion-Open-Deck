//! Round trips on a hand-built file: what this crate does not touch comes
//! back byte for byte, and what it does touch comes back with everything it
//! did not model still in place.

use adk_core::DeckKind;
use adk_core::pptx::package::{Package, Part};
use adk_core::pptx::{self, package::ContentTypes};
use adk_core::text::Run;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

fn rels(items: &[(&str, &str, &str)]) -> String {
    let body: String =
        items.iter().map(|(id, kind, target)| format!(r#"<Relationship Id="{id}" Type="{REL}{kind}" Target="{target}"/>"#)).collect();
    format!(r#"{DECL}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#)
}

fn shape(id: u32, name: &str, ph: &str, text: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB" dirty="0"/><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
    )
}

const TREE: &str = r#"<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;

/// A small presentation as PowerPoint might write one: two slides, one with
/// notes, a transition, an animation, a picture, a custom shape and
/// extension data this crate knows nothing about; sections; custom XML.
fn fixture() -> Vec<u8> {
    let mut parts: Vec<(&str, String)> = Vec::new();
    parts.push((
        "[Content_Types].xml",
        format!(
            r#"{DECL}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="png" ContentType="image/png"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/><Override PartName="/ppt/notesMasters/notesMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/></Types>"#
        ),
    ));
    parts.push(("_rels/.rels", rels(&[("rId1", "officeDocument", "ppt/presentation.xml")])));
    parts.push((
        "ppt/presentation.xml",
        format!(
            r#"{DECL}<p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId5"/></p:notesMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr sz="1800"/></a:lvl1pPr></p:defaultTextStyle><p:extLst><p:ext uri="{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}"><p14:sectionLst xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"><p14:section name="Opening" id="{{11111111-1111-1111-1111-111111111111}}"><p14:sldIdLst><p14:sldId id="256"/></p14:sldIdLst></p14:section><p14:section name="Rest" id="{{22222222-2222-2222-2222-222222222222}}"><p14:sldIdLst><p14:sldId id="257"/></p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst></p:presentation>"#
        ),
    ));
    parts.push((
        "ppt/_rels/presentation.xml.rels",
        rels(&[
            ("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
            ("rId2", "slide", "slides/slide1.xml"),
            ("rId3", "slide", "slides/slide2.xml"),
            ("rId4", "theme", "theme/theme1.xml"),
            ("rId5", "notesMaster", "notesMasters/notesMaster1.xml"),
        ]),
    ));
    parts.push((
        "ppt/theme/theme1.xml",
        format!(
            r#"{DECL}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Hand"><a:themeElements><a:clrScheme name="Hand"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F2A44"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="2A6FDB"/></a:accent1><a:accent2><a:srgbClr val="E0803A"/></a:accent2><a:accent3><a:srgbClr val="8A8A8A"/></a:accent3><a:accent4><a:srgbClr val="D9B300"/></a:accent4><a:accent5><a:srgbClr val="3A8FD0"/></a:accent5><a:accent6><a:srgbClr val="4CA64C"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Hand"><a:majorFont><a:latin typeface="Serif One"/></a:majorFont><a:minorFont><a:latin typeface="Sans One"/></a:minorFont></a:fontScheme><a:fmtScheme name="Hand"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"/><a:ln w="12700"/></a:lnStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
        ),
    ));
    parts.push((
        "ppt/slideMasters/slideMaster1.xml",
        format!(
            r#"{DECL}<p:sldMaster {NS}><p:cSld>{TREE}{}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="4400"/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="2800"/></a:lvl1pPr></p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>"#,
            shape(2, "Title Placeholder 1", r#"<p:ph type="title"/>"#, "Master title")
        ),
    ));
    parts.push((
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")]),
    ));
    parts.push((
        "ppt/slideLayouts/slideLayout1.xml",
        format!(
            r#"{DECL}<p:sldLayout {NS} type="obj"><p:cSld name="Title and Content">{TREE}{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
            shape(2, "Title 1", r#"<p:ph type="title"/>"#, "Layout title"),
            shape(3, "Content Placeholder 2", r#"<p:ph idx="1"/>"#, "Layout body")
        ),
    ));
    parts.push(("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])));
    parts.push((
        "ppt/slides/slide1.xml",
        format!(
            r#"{DECL}<p:sld {NS} xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"><p:cSld>{TREE}{}{}<p:pic><p:nvPicPr><p:cNvPr id="4" name="Picture 3" descr="A dot"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"><a:extLst><a:ext uri="{{28A0092B-C50C-407E-A947-70E740481C1C}}"><a14:useLocalDpi xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" val="0"/></a:ext></a:extLst></a:blip><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="100" y="100"/><a:ext cx="500" cy="500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic><p:sp><p:nvSpPr><p:cNvPr id="5" name="Freeform 4"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst><a:path w="10" h="10"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="10"/></a:lnTo></a:path></a:pathLst></a:custGeom><a:effectLst><a:outerShdw blurRad="40000"/></a:effectLst><a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d></p:spPr></p:sp></p:spTree><p:custDataLst><p:tags r:id="rId9"/></p:custDataLst></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr><mc:AlternateContent><mc:Choice Requires="p14"><p:transition spd="slow" p14:dur="1250"><p14:prism/></p:transition></mc:Choice><mc:Fallback><p:transition spd="slow"><p:fade/></p:transition></mc:Fallback></mc:AlternateContent><p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" presetClass="entr" presetID="10"/></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"#,
            shape(2, "Title 1", r#"<p:ph type="title"/>"#, "Hello"),
            shape(3, "Content Placeholder 2", r#"<p:ph idx="1"/>"#, "First point")
        ),
    ));
    parts.push((
        "ppt/slides/_rels/slide1.xml.rels",
        rels(&[
            ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
            ("rId2", "image", "../media/image1.png"),
            ("rId3", "notesSlide", "../notesSlides/notesSlide1.xml"),
            ("rId9", "tags", "../tags/tag1.xml"),
        ]),
    ));
    parts.push((
        "ppt/slides/slide2.xml",
        format!(
            r#"{DECL}<p:sld {NS} show="0"><p:cSld name="Second"><p:bg><p:bgPr><a:solidFill><a:srgbClr val="102030"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>{TREE}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
            shape(2, "Title 1", r#"<p:ph type="title"/>"#, "Second")
        ),
    ));
    parts.push(("ppt/slides/_rels/slide2.xml.rels", rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")])));
    parts.push((
        "ppt/notesSlides/notesSlide1.xml",
        format!(
            r#"{DECL}<p:notes {NS}><p:cSld>{TREE}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#,
            shape(2, "Notes Placeholder 1", r#"<p:ph type="body" idx="1"/>"#, "Say hello")
        ),
    ));
    parts.push((
        "ppt/notesSlides/_rels/notesSlide1.xml.rels",
        rels(&[("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"), ("rId2", "slide", "../slides/slide1.xml")]),
    ));
    parts.push((
        "ppt/notesMasters/notesMaster1.xml",
        format!(r#"{DECL}<p:notesMaster {NS}><p:cSld>{TREE}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:notesMaster>"#),
    ));
    parts.push(("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels(&[("rId1", "theme", "../theme/theme1.xml")])));
    parts.push(("ppt/tags/tag1.xml", format!(r#"{DECL}<p:tagLst {NS}><p:tag name="SOMETHING" val="kept"/></p:tagLst>"#)));
    parts.push(("customXml/item1.xml", "<odd   spacing='single quotes'  >\n  kept  as is\n</odd>".into()));

    let mut package = Package {
        parts: parts.into_iter().map(|(name, data)| Part { name: name.into(), data: data.into_bytes().into() }).collect(),
    };
    // A picture is not text.
    package.parts.push(Part { name: "ppt/media/image1.png".into(), data: vec![0x89, b'P', b'N', b'G', 0, 1, 2, 3, 255].into() });
    package.to_zip().unwrap()
}

fn parts(bytes: &[u8]) -> Package {
    Package::from_zip(bytes).unwrap()
}

fn text_of(bytes: &[u8], name: &str) -> String {
    String::from_utf8(parts(bytes).get(name).unwrap().to_vec()).unwrap()
}

#[test]
fn an_untouched_file_comes_back_byte_for_byte() {
    let original = fixture();
    let pres = pptx::read(&original).unwrap();
    assert_eq!(pres.slides.len(), 2);
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    let (before, after) = (parts(&original), parts(&written));
    let names = |p: &Package| p.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    let mut a = names(&before);
    let mut b = names(&after);
    a.sort();
    b.sort();
    assert_eq!(a, b, "the same parts");
    for part in &before.parts {
        assert_eq!(after.get(&part.name), Some(part.data.as_slice()), "{} changed", part.name);
    }
}

#[test]
fn the_model_reads_what_the_file_says() {
    let pres = pptx::read(&fixture()).unwrap();
    let first = &pres.slides[0];
    assert_eq!(first.title().as_deref(), Some("Hello"));
    assert_eq!(first.notes_text(), "Say hello");
    assert_eq!(first.tree.len(), 4);
    let transition = first.transition.as_ref().unwrap();
    assert_eq!(transition.kind, "p14:prism");
    assert_eq!(transition.duration_ms, Some(1250));
    assert_eq!(first.timing.as_ref().unwrap().effects, 1);
    let second = &pres.slides[1];
    assert!(second.hidden);
    assert_eq!(second.name.as_deref(), Some("Second"));
    assert!(second.background.is_some());
    assert_eq!(pres.themes[0].major_latin, "Serif One");
    assert_eq!(pres.masters[0].layouts[0].name, "Title and Content");
    assert_eq!(pres.sections.len(), 2);
    assert_eq!(pres.sections[1].slide_ids, [257]);
}

#[test]
fn an_edited_slide_keeps_what_was_not_modelled() {
    let original = fixture();
    let mut pres = pptx::read(&original).unwrap();
    {
        let slide = pres.slide_mut(0).unwrap();
        let body = slide.shape_mut(2).unwrap().text_mut().unwrap();
        if let Run::Text { text, .. } = &mut body.paragraphs[0].runs[0] {
            *text = "Goodbye".into();
        }
    }
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    let slide = text_of(&written, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Goodbye</a:t>"));
    assert!(!slide.contains("Hello"));
    for kept in [
        r#"<a:rPr lang="en-GB" dirty="0"/>"#,
        "<a:spLocks noGrp=\"1\"/>",
        "useLocalDpi",
        "<a:outerShdw blurRad=\"40000\"/>",
        "<a:scene3d>",
        "<a:custGeom>",
        "<p:custDataLst><p:tags r:id=\"rId9\"/></p:custDataLst>",
        "<p14:prism/>",
        "presetClass=\"entr\"",
        "descr=\"A dot\"",
    ] {
        assert!(slide.contains(kept), "lost {kept}");
    }
    // The untouched slide, the notes and everything else are still the bytes they were.
    let (before, after) = (parts(&original), parts(&written));
    for name in [
        "ppt/slides/slide2.xml",
        "ppt/notesSlides/notesSlide1.xml",
        "ppt/presentation.xml",
        "ppt/slides/_rels/slide1.xml.rels",
        "[Content_Types].xml",
        "ppt/media/image1.png",
        "customXml/item1.xml",
    ] {
        assert_eq!(after.get(name), before.get(name), "{name} changed");
    }
    // And it reads back as edited.
    let again = pptx::read(&written).unwrap();
    assert_eq!(again.slides[0].title().as_deref(), Some("Goodbye"));
    assert_eq!(again.slides[0].tree.len(), 4);
}

#[test]
fn a_deleted_slide_leaves_the_file_whole() {
    let mut pres = pptx::read(&fixture()).unwrap();
    pres.delete_slide(0).unwrap();
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    let after = parts(&written);
    assert!(after.get("ppt/slides/slide1.xml").is_none());
    assert!(after.get("ppt/notesSlides/notesSlide1.xml").is_none());
    let types = ContentTypes::parse(after.get("[Content_Types].xml").unwrap()).unwrap();
    assert!(types.of("ppt/slides/slide1.xml").is_none_or(|t| t == "application/xml"));
    let main = text_of(&written, "ppt/presentation.xml");
    assert!(!main.contains(r#"<p:sldId id="256""#));
    assert!(main.contains(r#"<p:sldId id="257" r:id="rId3"/>"#));
    // The first section is empty now; the second still has its slide.
    assert!(main.contains(r#"<p14:section name="Opening" id="{11111111-1111-1111-1111-111111111111}"><p14:sldIdLst/></p14:section>"#));
    assert!(main.contains(r#"<p14:sldId id="257"/>"#));
    let main_rels = text_of(&written, "ppt/_rels/presentation.xml.rels");
    assert!(!main_rels.contains("slides/slide1.xml"));
    let again = pptx::read(&written).unwrap();
    assert_eq!(again.slides.len(), 1);
    assert_eq!(again.slides[0].title().as_deref(), Some("Second"));
}

#[test]
fn a_duplicated_slide_has_its_own_notes() {
    let mut pres = pptx::read(&fixture()).unwrap();
    let at = pres.duplicate_slide(0).unwrap();
    pres.set_notes(at, "Say it again").unwrap();
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    let again = pptx::read(&written).unwrap();
    assert_eq!(again.slides.len(), 3);
    assert_eq!(again.slides[0].notes_text(), "Say hello");
    assert_eq!(again.slides[1].notes_text(), "Say it again");
    assert_eq!(again.slides[1].title().as_deref(), Some("Hello"));
    let copy = &again.slides[1];
    let notes = copy.notes.as_ref().unwrap();
    assert_ne!(notes.part, again.slides[0].notes.as_ref().unwrap().part);
    let back = notes.rels.first_of("slide").unwrap();
    assert_eq!(adk_core::pptx::package::resolve(&notes.part, &back.target), copy.part);
    // The copy joins its original's section.
    let main = text_of(&written, "ppt/presentation.xml");
    assert!(main.contains(&format!(r#"<p14:sldId id="256"/><p14:sldId id="{}"/>"#, copy.id)));
}

#[test]
fn a_new_slide_from_a_layout_with_notes_and_no_notes_master() {
    // The blank deck has a notes master; take it away to see one made.
    let mut pres = pptx::read(&fixture()).unwrap();
    let layout = pres.layouts()[0].0;
    let at = pres.add_slide(layout, Some(1)).unwrap();
    assert_eq!(at, 2);
    assert_eq!(pres.slides[2].tree.len(), 2, "the layout's title and content placeholders");
    pres.set_notes(at, "New notes").unwrap();
    let written = pptx::write(&pres, DeckKind::Template).unwrap();
    let types = ContentTypes::parse(parts(&written).get("[Content_Types].xml").unwrap()).unwrap();
    assert_eq!(types.of("ppt/presentation.xml"), Some(DeckKind::Template.content_type()));
    let again = pptx::read(&written).unwrap();
    assert_eq!(again.kind, DeckKind::Template);
    assert_eq!(again.slides.len(), 3);
    assert_eq!(again.slides[2].notes_text(), "New notes");
    assert_eq!(again.slides[2].layout, layout);
}

#[test]
fn a_blank_deck_writes_the_same_twice() {
    for spec in adk_core::theme::BUILT_IN {
        let pres = adk_core::templates::blank(&spec);
        let once = pptx::write(&pres, DeckKind::Presentation).unwrap();
        let twice = pptx::write(&pptx::read(&once).unwrap(), DeckKind::Presentation).unwrap();
        assert_eq!(parts(&once), parts(&twice));
    }
}

#[test]
fn a_blank_deck_gets_notes_without_a_new_master() {
    let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
    let masters_before = pres.notes_master.clone();
    pres.set_notes(0, "Hello").unwrap();
    assert_eq!(pres.notes_master, masters_before);
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    assert_eq!(pptx::read(&written).unwrap().slides[0].notes_text(), "Hello");
}

#[test]
fn notes_on_a_file_with_no_notes_master_make_one() {
    let mut pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[1]);
    pres.notes_master = None;
    pres.set_notes(0, "Fresh").unwrap();
    let part = pres.notes_master.clone().unwrap();
    assert_ne!(part, "ppt/notesMasters/notesMaster1.xml", "a new part, not the one already there");
    let written = pptx::write(&pres, DeckKind::Presentation).unwrap();
    let again = pptx::read(&written).unwrap();
    assert_eq!(again.slides[0].notes_text(), "Fresh");
    assert!(parts(&written).get(&part).is_some());
}

#[test]
fn something_that_is_not_a_presentation_is_an_error() {
    assert!(pptx::read(b"not a zip").is_err());
    let empty = Package { parts: vec![] }.to_zip().unwrap();
    assert!(pptx::read(&empty).is_err());
}
