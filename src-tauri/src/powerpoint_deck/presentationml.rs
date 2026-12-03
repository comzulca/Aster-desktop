#[path = "chart.rs"]
mod chart;

use super::{DeckExport, Slide, Theme};
use crate::office_package;
use std::fmt::Write;

const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const SLIDE_MIME: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const EMU: u32 = 9525;
const FONT: &str = "Arial";

type Parts = Vec<(String, Vec<u8>)>;

#[derive(Clone, Copy)]
struct Palette {
    dark: &'static str,
    foreground: &'static str,
    background: &'static str,
    accent: &'static str,
    band: &'static str,
}

impl Theme {
    fn palette(self) -> Palette {
        match self {
            Self::Executive => Palette {
                dark: "102E42",
                foreground: "183041",
                background: "F3F7FB",
                accent: "176F77",
                band: "E2ECF4",
            },
            Self::Editorial => Palette {
                dark: "293723",
                foreground: "333227",
                background: "FAF5EA",
                accent: "856119",
                band: "EFE7D5",
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl Rect {
    const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    fn transform(self, out: &mut String, namespace: &str) {
        write!(out, r#"<{namespace}:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></{namespace}:xfrm>"#,
            self.x * EMU, self.y * EMU, self.w * EMU, self.h * EMU).unwrap();
    }

    fn contain(self, width: u32, height: u32) -> Self {
        let (w, h) = if width * self.h > height * self.w {
            (self.w, (height * self.w / width).max(1))
        } else {
            ((width * self.h / height).max(1), self.h)
        };
        Self::new(self.x + (self.w - w) / 2, self.y + (self.h - h) / 2, w, h)
    }
}

fn part(parts: &mut Parts, name: impl Into<String>, xml: String) {
    parts.push((name.into(), xml.into_bytes()));
}

pub(super) fn archive(deck: &DeckExport, pictures: &[Option<Vec<u8>>]) -> Option<Vec<u8>> {
    let palette = deck.theme.palette();
    let mut parts = Vec::new();
    part(&mut parts, "[Content_Types].xml", types(deck));
    part(
        &mut parts,
        "_rels/.rels",
        relationships(&[
            (
                "rDocument",
                &format!("{R}/officeDocument"),
                "ppt/presentation.xml",
            ),
            (
                "rCore",
                &format!("{PKG}/metadata/core-properties"),
                "docProps/core.xml",
            ),
        ]),
    );
    part(&mut parts, "docProps/core.xml", metadata(&deck.title));
    part(
        &mut parts,
        "ppt/presentation.xml",
        presentation(deck.slides.len()),
    );
    part(
        &mut parts,
        "ppt/_rels/presentation.xml.rels",
        presentation_relationships(deck.slides.len()),
    );
    part(
        &mut parts,
        "ppt/slideMasters/slideMaster1.xml",
        slide_master(),
    );
    part(
        &mut parts,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        relationships(&[
            (
                "rLayout",
                &format!("{R}/slideLayout"),
                "../slideLayouts/slideLayout1.xml",
            ),
            ("rTheme", &format!("{R}/theme"), "../theme/theme1.xml"),
        ]),
    );
    part(
        &mut parts,
        "ppt/slideLayouts/slideLayout1.xml",
        slide_layout(),
    );
    part(
        &mut parts,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        relationships(&[(
            "rMaster",
            &format!("{R}/slideMaster"),
            "../slideMasters/slideMaster1.xml",
        )]),
    );
    part(&mut parts, "ppt/theme/theme1.xml", theme(palette));

    for (index, item) in deck.slides.iter().enumerate() {
        let number = index + 1;
        part(
            &mut parts,
            format!("ppt/slides/slide{number}.xml"),
            render_slide(item, palette),
        );
        let kind = format!("{R}/slideLayout");
        let mut links = vec![("rLayout", kind.as_str(), "../slideLayouts/slideLayout1.xml")];
        let relation;
        let location;
        match item {
            Slide::Chart { series, points, .. } => {
                relation = format!("{R}/chart");
                location = format!("../charts/chart{number}.xml");
                links.push(("rChart", &relation, &location));
                chart::add_parts(&mut parts, number, series, points, palette)?;
            }
            Slide::Picture { .. } => {
                relation = format!("{R}/image");
                location = format!("../media/image{number}.png");
                links.push(("rImage", &relation, &location));
                parts.push((
                    format!("ppt/media/image{number}.png"),
                    pictures[index].as_ref()?.clone(),
                ));
            }
            _ => {}
        }
        part(
            &mut parts,
            format!("ppt/slides/_rels/slide{number}.xml.rels"),
            relationships(&links),
        );
    }
    let entries: Vec<_> = parts
        .iter()
        .map(|(name, data)| (name.as_str(), data.as_slice()))
        .collect();
    office_package::store(&entries)
}

pub(super) fn escaped(text: &str) -> String {
    let mut output = String::new();
    for ch in text.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(ch),
        }
    }
    output
}

fn metadata(title: &str) -> String {
    format!(
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        escaped(title)
    )
}

fn relationships(items: &[(&str, &str, &str)]) -> String {
    let mut out = format!(r#"<Relationships xmlns="{PKG}">"#);
    for (id, kind, target) in items {
        write!(
            out,
            r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"/>"#
        )
        .unwrap();
    }
    out.push_str("</Relationships>");
    out
}

fn types(deck: &DeckExport) -> String {
    let mut out = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Default Extension="png" ContentType="image/png"/>
<Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/>
<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
<Override PartName="/ppt/presentation.xml" ContentType="{SLIDE_MIME}.presentation.main+xml"/>
<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{SLIDE_MIME}.slideMaster+xml"/>
<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="{SLIDE_MIME}.slideLayout+xml"/>
<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#
    );
    for (index, slide) in deck.slides.iter().enumerate() {
        let n = index + 1;
        write!(out, r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="{SLIDE_MIME}.slide+xml"/>"#).unwrap();
        if matches!(slide, Slide::Chart { .. }) {
            write!(out, r#"<Override PartName="/ppt/charts/chart{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#).unwrap();
        }
    }
    out.push_str("</Types>");
    out
}

fn presentation(number: usize) -> String {
    let mut out = format!(
        r#"<p:presentation xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rMaster"/></p:sldMasterIdLst><p:sldIdLst>"#
    );
    for index in 1..=number {
        write!(
            out,
            r#"<p:sldId id="{}" r:id="rSlide{index}"/>"#,
            255 + index
        )
        .unwrap();
    }
    write!(out, r#"</p:sldIdLst><p:sldSz cx="{}" cy="{}" type="screen16x9"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#, WIDTH * EMU, HEIGHT * EMU).unwrap();
    out
}

fn presentation_relationships(number: usize) -> String {
    let mut out = format!(
        r#"<Relationships xmlns="{PKG}"><Relationship Id="rMaster" Type="{R}/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#
    );
    for index in 1..=number {
        write!(out, r#"<Relationship Id="rSlide{index}" Type="{R}/slide" Target="slides/slide{index}.xml"/>"#).unwrap();
    }
    out.push_str("</Relationships>");
    out
}

const GROUP_START: &str = r#"<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
const MAP: &str = r#"<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>"#;

fn slide_master() -> String {
    format!(
        r#"<p:sldMaster xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}"><p:cSld name="Aster">{GROUP_START}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rLayout"/></p:sldLayoutIdLst></p:sldMaster>"#
    )
}

fn slide_layout() -> String {
    format!(
        r#"<p:sldLayout xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}" type="blank" preserve="1"><p:cSld name="Aster Blank">{GROUP_START}</p:spTree></p:cSld>{MAP}</p:sldLayout>"#
    )
}

fn theme(palette: Palette) -> String {
    let mut out = format!(
        r#"<a:theme xmlns:a="{A}" name="Aster"><a:themeElements><a:clrScheme name="Aster">"#
    );
    for (kind, color) in [
        ("dk1", palette.foreground),
        ("lt1", "FFFFFF"),
        ("dk2", palette.dark),
        ("lt2", palette.background),
        ("accent1", palette.accent),
        ("accent2", "395D75"),
        ("accent3", "C39055"),
        ("accent4", "4A7369"),
        ("accent5", "946144"),
        ("accent6", "819789"),
        ("hlink", "245164"),
        ("folHlink", "5A476F"),
    ] {
        write!(out, r#"<a:{kind}><a:srgbClr val="{color}"/></a:{kind}>"#).unwrap();
    }
    write!(out, r#"</a:clrScheme><a:fontScheme name="Aster"><a:majorFont><a:latin typeface="{FONT}"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="{FONT}"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Aster"><a:fillStyleLst>"#).unwrap();
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    out.push_str(&fill.repeat(3));
    out.push_str("</a:fillStyleLst><a:lnStyleLst>");
    for width in [6350, 12700, 19050] {
        write!(out, r#"<a:ln w="{width}">{fill}</a:ln>"#).unwrap();
    }
    out.push_str("</a:lnStyleLst><a:effectStyleLst>");
    out.push_str(&"<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3));
    out.push_str("</a:effectStyleLst><a:bgFillStyleLst>");
    out.push_str(&fill.repeat(3));
    out.push_str("</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>");
    out
}

struct SlideXml {
    body: String,
    next: u32,
}

impl SlideXml {
    fn new(title: &str, color: &str) -> Self {
        Self {
            body: format!(
                r#"<p:sld xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}"><p:cSld name="{}"><p:bg><p:bgPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>{GROUP_START}"#,
                escaped(title)
            ),
            next: 2,
        }
    }

    fn open_shape(&mut self, name: &str, rect: Rect, text_box: bool) {
        let id = self.next;
        self.next += 1;
        write!(self.body, r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr txBox="{}"/><p:nvPr/></p:nvSpPr><p:spPr>"#, u8::from(text_box)).unwrap();
        rect.transform(&mut self.body, "a");
        self.body
            .push_str(r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#);
    }

    fn rect(&mut self, rect: Rect, color: &str) {
        self.open_shape("Accent", rect, false);
        write!(self.body, r#"<a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#).unwrap();
    }

    fn text(&mut self, name: &str, rect: Rect, text: &str, size: u32, color: &str, bold: bool) {
        self.open_shape(name, rect, true);
        self.body.push_str(r#"<a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"><a:normAutofit/></a:bodyPr><a:lstStyle/>"#);
        paragraph(&mut self.body, text, size, color, bold, false);
        self.body.push_str("</p:txBody></p:sp>");
    }

    fn point(&mut self, rect: Rect, text: &str, color: &str) {
        self.open_shape("Bullet point", rect, true);
        self.body.push_str(r#"<a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"><a:normAutofit/></a:bodyPr><a:lstStyle/>"#);
        paragraph(&mut self.body, text, 2300, color, false, true);
        self.body.push_str("</p:txBody></p:sp>");
    }

    fn graphic(&mut self, name: &str, rect: Rect, uri: &str) {
        let id = self.next;
        self.next += 1;
        write!(self.body, r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="{name}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#).unwrap();
        rect.transform(&mut self.body, "p");
        write!(self.body, r#"<a:graphic><a:graphicData uri="{uri}">"#).unwrap();
    }

    fn end_graphic(&mut self) {
        self.body
            .push_str("</a:graphicData></a:graphic></p:graphicFrame>");
    }

    fn picture(&mut self, rect: Rect, alt: &str) {
        let id = self.next;
        self.next += 1;
        write!(self.body, r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture" descr="{}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rImage"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>"#, escaped(alt)).unwrap();
        rect.transform(&mut self.body, "a");
        self.body
            .push_str(r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#);
    }
}

fn paragraph(out: &mut String, text: &str, size: u32, color: &str, bold: bool, bullet: bool) {
    out.push_str("<a:p>");
    if bullet {
        out.push_str(r#"<a:pPr marL="365760" indent="-230000"><a:buChar char="•"/></a:pPr>"#);
    } else {
        out.push_str("<a:pPr><a:buNone/></a:pPr>");
    }
    write!(out, r#"<a:r><a:rPr lang="en-US" sz="{size}" b="{}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="{FONT}"/><a:ea typeface="{FONT}"/><a:cs typeface="{FONT}"/></a:rPr><a:t>{}</a:t></a:r></a:p>"#, u8::from(bold), escaped(text)).unwrap();
}

fn render_slide(slide: &Slide, palette: Palette) -> String {
    let cover = matches!(slide, Slide::Cover { .. });
    let mut page = SlideXml::new(
        slide.title(),
        if cover {
            palette.dark
        } else {
            palette.background
        },
    );
    if let Slide::Cover { title, subtitle } = slide {
        page.rect(Rect::new(100, 162, 94, 6), "D4DCB1");
        page.text(
            "Cover title",
            Rect::new(100, 204, 1080, 232),
            title,
            4000,
            "FFFFFF",
            true,
        );
        if !subtitle.is_empty() {
            page.text(
                "Subtitle",
                Rect::new(102, 446, 1040, 111),
                subtitle,
                2200,
                "EBF1F4",
                false,
            );
        }
    } else {
        page.text(
            "Slide title",
            Rect::new(96, 57, 1088, 117),
            slide.title(),
            3200,
            palette.foreground,
            true,
        );
        page.rect(Rect::new(96, 181, 86, 5), palette.accent);
        match slide {
            Slide::Bullets { bullets, .. } => {
                for (i, bullet) in bullets.iter().enumerate() {
                    page.point(
                        Rect::new(99, 221 + i as u32 * 85, 1070, 75),
                        bullet,
                        palette.foreground,
                    );
                }
            }
            Slide::Table { headers, rows, .. } => table(&mut page, headers, rows, palette),
            Slide::Chart { .. } => {
                page.graphic(
                    "Editable bar chart",
                    Rect::new(92, 209, 1100, 430),
                    chart::C,
                );
                write!(
                    page.body,
                    r#"<c:chart xmlns:c="{}" r:id="rChart"/>"#,
                    chart::C
                )
                .unwrap();
                page.end_graphic();
            }
            Slide::Picture {
                picture,
                alt,
                caption,
                ..
            } => {
                page.picture(
                    Rect::new(112, 211, 1056, 390).contain(picture.width, picture.height),
                    alt,
                );
                if !caption.is_empty() {
                    page.text(
                        "Picture caption",
                        Rect::new(100, 616, 1080, 63),
                        caption,
                        1700,
                        palette.foreground,
                        false,
                    );
                }
            }
            Slide::Cover { .. } => unreachable!(),
        }
    }
    write!(page.body, "</p:spTree></p:cSld>{MAP}</p:sld>").unwrap();
    page.body
}

fn table(page: &mut SlideXml, headers: &[String], rows: &[Vec<String>], palette: Palette) {
    let w = 1080 / headers.len() as u32;
    let row_height = 63;
    let long_cell = headers
        .iter()
        .chain(rows.iter().flatten())
        .any(|cell| cell.encode_utf16().count() > 20);
    let font_size = if headers.len() >= 3 && long_cell {
        1200
    } else {
        1550
    };
    let rect = Rect::new(
        100,
        213,
        w * headers.len() as u32,
        row_height * (rows.len() as u32 + 1),
    );
    page.graphic(
        "Editable table",
        rect,
        "http://schemas.openxmlformats.org/drawingml/2006/table",
    );
    page.body
        .push_str(r#"<a:tbl><a:tblPr firstRow="1"/><a:tblGrid>"#);
    for _ in headers {
        write!(page.body, r#"<a:gridCol w="{}"/>"#, w * EMU).unwrap();
    }
    page.body.push_str("</a:tblGrid>");
    for (i, row) in std::iter::once(headers)
        .chain(rows.iter().map(Vec::as_slice))
        .enumerate()
    {
        let color = if i == 0 { "FFFFFF" } else { palette.foreground };
        let fill = if i == 0 {
            palette.dark
        } else if i % 2 == 0 {
            palette.band
        } else {
            "FFFFFF"
        };
        write!(page.body, r#"<a:tr h="{}">"#, row_height * EMU).unwrap();
        for cell in row {
            page.body
                .push_str(r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>"#);
            paragraph(&mut page.body, cell, font_size, color, i == 0, false);
            write!(page.body, r#"</a:txBody><a:tcPr marL="125000" marR="125000" marT="33000" marB="33000" anchor="ctr"><a:solidFill><a:srgbClr val="{fill}"/></a:solidFill></a:tcPr></a:tc>"#).unwrap();
        }
        page.body.push_str("</a:tr>");
    }
    page.body.push_str("</a:tbl>");
    page.end_graphic();
}
