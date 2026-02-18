//! The blank presentation, written from values.
//!
//! Nothing here is copied from a Microsoft file. The master, its layouts and
//! the notes master are laid out on this crate's own grid (three quarters of
//! an inch of margin on a 16:9 slide), in the theme's own colours and fonts.
//! The package is written as XML and then read back through `pptx::read`, so
//! a new deck is exactly what opening that file would give.

use crate::potx::DeckKind;
use crate::pptx::package::{Package, Part, content_type, rel_type, rels_name};
use crate::presentation::Presentation;
use crate::theme::ThemeSpec;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const DECL: &str = crate::xml::STANDALONE;

/// The slide, 13.333 by 7.5 inches.
const SLIDE_W: i64 = 12_192_000;
/// Three quarters of an inch.
const MARGIN: i64 = 685_800;
const CONTENT_W: i64 = SLIDE_W - 2 * MARGIN;

/// A box on the slide: x, y, width, height.
type Rect = (i64, i64, i64, i64);

const TITLE: Rect = (MARGIN, 365_760, CONTENT_W, 1_325_880);
const BODY: Rect = (MARGIN, 1_828_800, CONTENT_W, 4_389_120);
const FOOTER_Y: i64 = 6_355_080;
const FOOTER_H: i64 = 365_760;
const DATE: Rect = (MARGIN, FOOTER_Y, 2_743_200, FOOTER_H);
const FOOTER: Rect = (4_000_500, FOOTER_Y, 4_191_000, FOOTER_H);
const NUMBER: Rect = (SLIDE_W - MARGIN - 2_743_200, FOOTER_Y, 2_743_200, FOOTER_H);

fn xfrm(r: Rect) -> String {
    format!(r#"<a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#, r.0, r.1, r.2, r.3)
}

/// One placeholder: `kind` empty for an object placeholder.
fn placeholder(id: u32, name: &str, kind: &str, idx: Option<u32>, at: Option<Rect>, body: &str, text: &str) -> String {
    let kind_attr = if kind.is_empty() { String::new() } else { format!(r#" type="{kind}""#) };
    let idx_attr = idx.map(|i| format!(r#" idx="{i}""#)).unwrap_or_default();
    let sp_pr = at.map(|r| format!("<p:spPr>{}</p:spPr>", xfrm(r))).unwrap_or_else(|| "<p:spPr/>".into());
    let paragraph =
        if text.is_empty() { "<a:p><a:endParaRPr/></a:p>".to_string() } else { format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>") };
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph{kind_attr}{idx_attr}/></p:nvPr></p:nvSpPr>{sp_pr}<p:txBody>{body}<a:lstStyle/>{paragraph}</p:txBody></p:sp>"#
    )
}

/// The date, footer and slide number placeholders every layout carries.
fn footers(first_id: u32, at_master: bool) -> String {
    let (dt, ftr, num) = if at_master { (Some(2), Some(3), Some(4)) } else { (Some(10), Some(11), Some(12)) };
    let small = |align: &str| {
        format!(r#"<a:bodyPr anchor="ctr"/><a:lstStyle><a:lvl1pPr algn="{align}"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>"#)
    };
    let field = |kind: &str, text: &str| format!(r#"<a:p><a:fld id="{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}" type="{kind}"><a:t>{text}</a:t></a:fld></a:p>"#);
    let sp = |id: u32, name: &str, kind: &str, idx: Option<u32>, at: Rect, align: &str, paragraph: String| {
        let idx = idx.map(|i| format!(r#" idx="{i}""#)).unwrap_or_default();
        let body = small(align);
        let sz = if kind == "ftr" { "quarter" } else { "half" };
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="{kind}" sz="{sz}"{idx}/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody>{body}{paragraph}</p:txBody></p:sp>"#,
            if at_master { xfrm(at) } else { String::new() }
        )
    };
    [
        sp(first_id, "Date Placeholder", "dt", dt, DATE, "l", field("datetimeFigureOut", "")),
        sp(first_id + 1, "Footer Placeholder", "ftr", ftr, FOOTER, "ctr", "<a:p><a:endParaRPr/></a:p>".into()),
        sp(first_id + 2, "Slide Number Placeholder", "sldNum", num, NUMBER, "r", field("slidenum", "&lt;#&gt;")),
    ]
    .concat()
}

const TREE_START: &str = r#"<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;

fn colour_map() -> &'static str {
    r#"bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink""#
}

/// One level of a text style: margin, indent, bullet, size.
fn level(n: u8, size: u32, bullet: bool, font: &str) -> String {
    let margin = if bullet { 228_600 + u32::from(n - 1) * 457_200 } else { 0 };
    let indent = if bullet { r#" indent="-228600""# } else { "" };
    let bullet = if bullet { r#"<a:buFont typeface="Liberation Sans"/><a:buChar char="&#8226;"/>"# } else { "<a:buNone/>" };
    format!(
        r#"<a:lvl{n}pPr marL="{margin}"{indent} algn="l" rtl="0"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPts val="1000"/></a:spcBef>{bullet}<a:defRPr sz="{size}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="{font}"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>"#
    )
}

fn master_xml() -> String {
    let title_style = r#"<p:titleStyle><a:lvl1pPr algn="l" rtl="0"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/><a:defRPr sz="4400" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr></p:titleStyle>"#;
    let body_levels: String =
        [(1, 2800), (2, 2400), (3, 2000), (4, 1800), (5, 1800)].iter().map(|(n, size)| level(*n, *size, true, "+mn-lt")).collect();
    let other = level(1, 1800, false, "+mn-lt");
    let layouts: String = (1..=LAYOUTS.len())
        .map(|i| format!(r#"<p:sldLayoutId id="{}" r:id="rId{i}"/>"#, 2_147_483_648u64 + i as u64))
        .collect();
    let title = placeholder(2, "Title Placeholder 1", "title", None, Some(TITLE), r#"<a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0" anchor="ctr"><a:normAutofit/></a:bodyPr>"#, "Click to edit Master title style");
    let body = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Text Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"><a:normAutofit/></a:bodyPr><a:lstStyle/>{}</p:txBody></p:sp>"#,
        xfrm(BODY),
        ["Click to edit Master text styles", "Second level", "Third level", "Fourth level", "Fifth level"]
            .iter()
            .enumerate()
            .map(|(lvl, text)| {
                let ppr = if lvl == 0 { String::new() } else { format!(r#"<a:pPr lvl="{lvl}"/>"#) };
                format!("<a:p>{ppr}<a:r><a:t>{text}</a:t></a:r></a:p>")
            })
            .collect::<String>()
    );
    format!(
        r#"{DECL}<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>{TREE_START}{title}{body}{}</p:spTree></p:cSld><p:clrMap {}/><p:sldLayoutIdLst>{layouts}</p:sldLayoutIdLst><p:txStyles>{title_style}<p:bodyStyle>{body_levels}</p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr>{other}</p:otherStyle></p:txStyles></p:sldMaster>"#,
        footers(4, true),
        colour_map()
    )
}

/// The layouts of the blank master: type, name, and what is on each.
const LAYOUTS: [(&str, &str); 6] = [
    ("title", "Title Slide"),
    ("obj", "Title and Content"),
    ("secHead", "Section Header"),
    ("twoObj", "Two Content"),
    ("titleOnly", "Title Only"),
    ("blank", "Blank"),
];

fn layout_xml(kind: &str, name: &str) -> String {
    let anchor_bottom = r#"<a:bodyPr anchor="b"><a:normAutofit/></a:bodyPr>"#;
    let plain = "<a:bodyPr/>";
    let centred = |size: u32| format!(r#"<a:lstStyle><a:lvl1pPr marL="0" indent="0" algn="ctr"><a:buNone/><a:defRPr sz="{size}"/></a:lvl1pPr></a:lstStyle>"#);
    let shapes = match kind {
        "title" => {
            let title = placeholder(2, "Title 1", "ctrTitle", None, Some((1_524_000, 1_122_680, 9_144_000, 2_387_600)), anchor_bottom, "Click to edit Master title style")
                .replacen("<a:lstStyle/>", &centred(6000), 1);
            let subtitle = placeholder(3, "Subtitle 2", "subTitle", Some(1), Some((1_524_000, 3_602_040, 9_144_000, 1_655_760)), plain, "Click to edit Master subtitle style")
                .replacen("<a:lstStyle/>", &centred(2400), 1);
            title + &subtitle
        }
        "obj" => {
            placeholder(2, "Title 1", "title", None, None, plain, "Click to edit Master title style")
                + &placeholder(3, "Content Placeholder 2", "", Some(1), None, plain, "Click to edit Master text styles")
        }
        "secHead" => {
            placeholder(2, "Title 1", "title", None, Some((MARGIN, 1_709_740, CONTENT_W, 2_852_740)), anchor_bottom, "Click to edit Master title style")
                .replacen("<a:lstStyle/>", r#"<a:lstStyle><a:lvl1pPr><a:defRPr sz="6000"/></a:lvl1pPr></a:lstStyle>"#, 1)
                + &placeholder(3, "Text Placeholder 2", "body", Some(1), Some((MARGIN, 4_589_460, CONTENT_W, 1_500_190)), plain, "Click to edit Master text styles")
                    .replacen("<a:lstStyle/>", r#"<a:lstStyle><a:lvl1pPr marL="0" indent="0"><a:buNone/><a:defRPr sz="2400"><a:solidFill><a:schemeClr val="tx1"><a:tint val="82000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>"#, 1)
        }
        "twoObj" => {
            let half = (CONTENT_W - 228_600) / 2;
            placeholder(2, "Title 1", "title", None, None, plain, "Click to edit Master title style")
                + &placeholder(3, "Content Placeholder 2", "", Some(1), Some((MARGIN, BODY.1, half, BODY.3)), plain, "Click to edit Master text styles")
                + &placeholder(4, "Content Placeholder 3", "", Some(2), Some((MARGIN + half + 228_600, BODY.1, half, BODY.3)), plain, "Click to edit Master text styles")
        }
        "titleOnly" => placeholder(2, "Title 1", "title", None, None, plain, "Click to edit Master title style"),
        _ => String::new(),
    };
    let preserve = if kind == "title" { r#" preserve="1""# } else { "" };
    format!(
        r#"{DECL}<p:sldLayout {NS} type="{kind}"{preserve}><p:cSld name="{name}">{TREE_START}{shapes}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
        footers(20, false)
    )
}

fn notes_master_xml() -> String {
    let image = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp>"#;
    let body = placeholder(3, "Notes Placeholder 2", "body", Some(3), Some((685_800, 4_400_550, 5_486_400, 3_600_450)), "<a:bodyPr/>", "Click to edit Master text styles");
    format!(
        r#"{DECL}<p:notesMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>{TREE_START}{image}{body}</p:spTree></p:cSld><p:clrMap {}/><p:notesStyle>{}</p:notesStyle></p:notesMaster>"#,
        colour_map(),
        level(1, 1200, false, "+mn-lt")
    )
}

fn rels(items: &[(&str, String)]) -> Vec<u8> {
    let body: String = items
        .iter()
        .enumerate()
        .map(|(i, (kind, target))| format!(r#"<Relationship Id="rId{}" Type="{kind}" Target="{target}"/>"#, i + 1))
        .collect();
    format!(r#"{DECL}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#).into_bytes()
}

fn title_slide_xml() -> String {
    let empty = |id: u32, name: &str, kind: &str, idx: Option<u32>| placeholder(id, name, kind, idx, None, "<a:bodyPr/>", "");
    format!(
        r#"{DECL}<p:sld {NS}><p:cSld>{TREE_START}{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
        empty(2, "Title 1", "ctrTitle", None),
        empty(3, "Subtitle 2", "subTitle", Some(1))
    )
}

fn theme_bytes(spec: &ThemeSpec) -> Vec<u8> {
    crate::xml::Document::new(crate::pptx::theme::write_theme(spec)).to_bytes()
}

/// A blank presentation in `theme`: one title slide, the six layouts.
pub fn blank(theme: &ThemeSpec) -> Presentation {
    let mut package = Package::default();
    let mut put = |name: &str, data: Vec<u8>| package.parts.push(Part { name: name.to_string(), data: data.into() });

    let mut overrides = vec![
        ("/ppt/presentation.xml", DeckKind::Presentation.content_type().to_string()),
        ("/ppt/slideMasters/slideMaster1.xml", content_type::SLIDE_MASTER.into()),
        ("/ppt/notesMasters/notesMaster1.xml", content_type::NOTES_MASTER.into()),
        ("/ppt/slides/slide1.xml", content_type::SLIDE.into()),
        ("/ppt/theme/theme1.xml", content_type::THEME.into()),
        ("/ppt/theme/theme2.xml", content_type::THEME.into()),
        ("/ppt/presProps.xml", content_type::PRES_PROPS.into()),
        ("/ppt/viewProps.xml", content_type::VIEW_PROPS.into()),
        ("/ppt/tableStyles.xml", content_type::TABLE_STYLES.into()),
        ("/docProps/core.xml", content_type::CORE.into()),
        ("/docProps/app.xml", content_type::EXTENDED.into()),
    ];
    let layout_names: Vec<String> = (1..=LAYOUTS.len()).map(|i| format!("/ppt/slideLayouts/slideLayout{i}.xml")).collect();
    for name in &layout_names {
        overrides.push((name.as_str(), content_type::SLIDE_LAYOUT.into()));
    }
    let types: String = overrides.iter().map(|(part, t)| format!(r#"<Override PartName="{part}" ContentType="{t}"/>"#)).collect();
    put(
        "[Content_Types].xml",
        format!(r#"{DECL}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="{}"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>{types}</Types>"#, content_type::RELATIONSHIPS).into_bytes(),
    );
    put(
        "_rels/.rels",
        rels(&[
            (rel_type::OFFICE_DOCUMENT, "ppt/presentation.xml".into()),
            (rel_type::CORE_PROPERTIES, "docProps/core.xml".into()),
            (rel_type::EXTENDED_PROPERTIES, "docProps/app.xml".into()),
        ]),
    );
    put(
        "docProps/core.xml",
        format!(r#"{DECL}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title></dc:title><dc:creator></dc:creator></cp:coreProperties>"#).into_bytes(),
    );
    put(
        "docProps/app.xml",
        format!(r#"{DECL}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Alterion Open Deck</Application><Slides>1</Slides></Properties>"#).into_bytes(),
    );
    let default_style = level(1, 1800, false, "+mn-lt");
    put(
        "ppt/presentation.xml",
        format!(
            r#"{DECL}<p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId6"/></p:notesMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId7"/></p:sldIdLst><p:sldSz cx="{SLIDE_W}" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr>{default_style}</p:defaultTextStyle></p:presentation>"#
        )
        .into_bytes(),
    );
    put(
        "ppt/_rels/presentation.xml.rels",
        rels(&[
            (rel_type::SLIDE_MASTER, "slideMasters/slideMaster1.xml".into()),
            (rel_type::THEME, "theme/theme1.xml".into()),
            ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps", "presProps.xml".into()),
            ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps", "viewProps.xml".into()),
            ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles", "tableStyles.xml".into()),
            (rel_type::NOTES_MASTER, "notesMasters/notesMaster1.xml".into()),
            (rel_type::SLIDE, "slides/slide1.xml".into()),
        ]),
    );
    put("ppt/presProps.xml", format!(r#"{DECL}<p:presentationPr {NS}/>"#).into_bytes());
    put("ppt/viewProps.xml", format!(r#"{DECL}<p:viewPr {NS}><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>"#).into_bytes());
    put(
        "ppt/tableStyles.xml",
        format!(r#"{DECL}<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"/>"#).into_bytes(),
    );
    put("ppt/theme/theme1.xml", theme_bytes(theme));
    put("ppt/theme/theme2.xml", theme_bytes(theme));
    put("ppt/slideMasters/slideMaster1.xml", master_xml().into_bytes());
    let mut master_rels: Vec<(&str, String)> =
        (1..=LAYOUTS.len()).map(|i| (rel_type::SLIDE_LAYOUT, format!("../slideLayouts/slideLayout{i}.xml"))).collect();
    master_rels.push((rel_type::THEME, "../theme/theme1.xml".into()));
    put("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&master_rels));
    for (i, (kind, name)) in LAYOUTS.iter().enumerate() {
        let part = format!("ppt/slideLayouts/slideLayout{}.xml", i + 1);
        put(&part, layout_xml(kind, name).into_bytes());
        put(&rels_name(&part), rels(&[(rel_type::SLIDE_MASTER, "../slideMasters/slideMaster1.xml".into())]));
    }
    put("ppt/notesMasters/notesMaster1.xml", notes_master_xml().into_bytes());
    put("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels(&[(rel_type::THEME, "../theme/theme2.xml".into())]));
    put("ppt/slides/slide1.xml", title_slide_xml().into_bytes());
    put("ppt/slides/_rels/slide1.xml.rels", rels(&[(rel_type::SLIDE_LAYOUT, "../slideLayouts/slideLayout1.xml".into())]));

    let bytes = package.to_zip().expect("a package built in memory zips");
    crate::pptx::read(&bytes).expect("the blank presentation reads back")
}

/// Put a plain notes master into a presentation that has none, so a notes
/// page can be made. Returns the master's part name.
pub fn add_notes_master(pres: &mut Presentation, theme_part: &str) -> String {
    let part = pres.free_part("ppt/notesMasters/notesMaster{}.xml");
    let spec = crate::theme::BUILT_IN[0];
    pres.package.put(theme_part, theme_bytes(&spec));
    pres.package.put(&part, notes_master_xml().into_bytes());
    let target = crate::pptx::package::relative_target(&part, theme_part);
    pres.package.put(&rels_name(&part), rels(&[(rel_type::THEME, target)]));
    let id = pres.rels.add(rel_type::NOTES_MASTER, crate::pptx::package::relative_target(&pres.main_part, &part));
    let list = crate::xml::Element::new("p:notesMasterIdLst")
        .with_child(crate::xml::Element::new("p:notesMasterId").with_attr("r:id", id));
    pres.xml.set_child(list, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz"]);
    part
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_makes_a_blank_deck() {
        for spec in crate::theme::BUILT_IN {
            let pres = blank(&spec);
            assert_eq!(pres.slides.len(), 1);
            assert_eq!(pres.masters.len(), 1);
            assert_eq!(pres.masters[0].layouts.len(), LAYOUTS.len());
            assert_eq!(pres.themes[0].name, spec.name);
            assert_eq!(pres.slide_size, crate::units::Size::WIDESCREEN);
            assert!(pres.notes_master.is_some());
            let names: Vec<String> = pres.layouts().into_iter().map(|(_, name)| name).collect();
            assert_eq!(names[0], "Title Slide");
            let slide = pres.slide(0).unwrap();
            assert_eq!(slide.layout.layout, 0);
            assert_eq!(slide.tree.len(), 2);
        }
    }
}
