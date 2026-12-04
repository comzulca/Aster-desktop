use super::{escaped, part, relationships, Palette, Parts, A, R};
use crate::{office_package, powerpoint_deck::ChartPoint};
use std::fmt::Write;

pub(super) const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const SHEET_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

pub(super) fn add_parts(
    parts: &mut Parts,
    number: usize,
    series: &str,
    points: &[ChartPoint],
    palette: Palette,
) -> Option<()> {
    part(
        parts,
        format!("ppt/charts/chart{number}.xml"),
        chart(series, points, palette),
    );
    part(
        parts,
        format!("ppt/charts/_rels/chart{number}.xml.rels"),
        relationships(&[(
            "rWorkbook",
            &format!("{R}/package"),
            &format!("../embeddings/data{number}.xlsx"),
        )]),
    );
    parts.push((
        format!("ppt/embeddings/data{number}.xlsx"),
        workbook(series, points)?,
    ));
    Some(())
}

fn chart(series: &str, points: &[ChartPoint], palette: Palette) -> String {
    let last = points.len() + 1;
    let count = points.len();
    let mut out = format!(
        r#"<c:chartSpace xmlns:c="{C}" xmlns:a="{A}" xmlns:r="{R}"><c:lang val="en-US"/><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/>
<c:barChart><c:barDir val="bar"/><c:grouping val="clustered"/><c:varyColors val="0"/><c:ser><c:idx val="0"/><c:order val="0"/>
<c:tx><c:strRef><c:f>Data!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>
<c:spPr><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>
<c:cat><c:strRef><c:f>Data!$A$2:$A${last}</c:f><c:strCache><c:ptCount val="{count}"/>"#,
        escaped(series),
        palette.accent
    );
    for (index, point) in points.iter().enumerate() {
        write!(
            out,
            r#"<c:pt idx="{index}"><c:v>{}</c:v></c:pt>"#,
            escaped(&point.label)
        )
        .unwrap();
    }
    write!(out, r#"</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Data!$B$2:$B${last}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{count}"/>"#).unwrap();
    for (index, point) in points.iter().enumerate() {
        write!(
            out,
            r#"<c:pt idx="{index}"><c:v>{}</c:v></c:pt>"#,
            point.value
        )
        .unwrap();
    }
    write!(out, r#"</c:numCache></c:numRef></c:val></c:ser>
<c:dLbls><c:numFmt formatCode="0.##" sourceLinked="0"/><c:dLblPos val="outEnd"/><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>
<c:gapWidth val="80"/><c:axId val="76860000"/><c:axId val="76860001"/></c:barChart>
<c:catAx><c:axId val="76860000"/><c:scaling><c:orientation val="maxMin"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="76860001"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx>
<c:valAx><c:axId val="76860001"/><c:scaling><c:orientation val="minMax"/><c:min val="0"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:majorGridlines/><c:numFmt formatCode="0.##" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="low"/><c:crossAx val="76860000"/><c:crosses val="max"/><c:crossBetween val="between"/></c:valAx>
</c:plotArea><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart>
<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>
<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1500"><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:latin typeface="Arial"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>
<c:externalData r:id="rWorkbook"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#, palette.foreground).unwrap();
    out
}

fn sheet_text(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut encoded = String::new();
    for (offset, ch) in text.char_indices() {
        if ch == '_'
            && bytes.get(offset + 1..offset + 7).is_some_and(|suffix| {
                suffix[0] == b'x'
                    && suffix[1..5].iter().all(u8::is_ascii_hexdigit)
                    && suffix[5] == b'_'
            })
        {
            encoded.push_str("_x005F_");
        } else {
            encoded.push(ch);
        }
    }
    escaped(&encoded)
}

fn workbook(series: &str, points: &[ChartPoint]) -> Option<Vec<u8>> {
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;
    let root = relationships(&[(
        "rSheetBook",
        &format!("{R}/officeDocument"),
        "xl/workbook.xml",
    )]);
    let book = format!(
        r#"<workbook xmlns="{SHEET_NS}" xmlns:r="{R}"><sheets><sheet name="Data" sheetId="1" r:id="rData"/></sheets></workbook>"#
    );
    let book_rels = relationships(&[("rData", &format!("{R}/worksheet"), "worksheets/sheet1.xml")]);
    let mut sheet = format!(
        r#"<worksheet xmlns="{SHEET_NS}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Category</t></is></c><c r="B1" t="inlineStr"><is><t>{}</t></is></c></row>"#,
        sheet_text(series),
    );
    for (index, point) in points.iter().enumerate() {
        let row = index + 2;
        write!(sheet, r#"<row r="{row}"><c r="A{row}" t="inlineStr"><is><t>{}</t></is></c><c r="B{row}" t="n"><v>{}</v></c></row>"#,
            sheet_text(&point.label), point.value).unwrap();
    }
    sheet.push_str("</sheetData></worksheet>");
    office_package::store(&[
        ("[Content_Types].xml", types),
        ("_rels/.rels", root.as_str()),
        ("xl/workbook.xml", book.as_str()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_str()),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ])
}
