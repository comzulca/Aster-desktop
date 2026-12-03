use super::{Cell, Format, SheetData, Summary, Theme, WorkbookExport, FIRST_DATA_ROW};
use crate::office_package;
use std::fmt::Write;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
const HEADER_ROW: usize = FIRST_DATA_ROW - 1;
const COUNT_FORMAT: usize = 7;
const STYLE_FORMATS: usize = 8;

pub(super) fn archive(book: &WorkbookExport, sheets: &[SheetData<'_>]) -> Option<Vec<u8>> {
    let count = sheets.len();
    let mut parts = vec![
        ("[Content_Types].xml".to_owned(), content_types(count)),
        ("_rels/.rels".to_owned(), root_relationships()),
        ("docProps/core.xml".to_owned(), metadata(&book.title)),
        ("xl/workbook.xml".to_owned(), workbook(sheets)),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            workbook_relationships(count),
        ),
        ("xl/styles.xml".to_owned(), styles(book.theme)),
    ];
    for (index, sheet) in sheets.iter().enumerate() {
        parts.push((
            format!("xl/worksheets/sheet{}.xml", index + 1),
            worksheet(sheet, &book.title, index == 0),
        ));
    }
    let entries: Vec<_> = parts
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_str()))
        .collect();
    office_package::store(&entries)
}

fn escape_char(xml: &mut String, ch: char) {
    match ch {
        '&' => xml.push_str("&amp;"),
        '<' => xml.push_str("&lt;"),
        '>' => xml.push_str("&gt;"),
        '"' => xml.push_str("&quot;"),
        '\'' => xml.push_str("&apos;"),
        _ => xml.push(ch),
    }
}

fn escape(xml: &mut String, text: &str) {
    for ch in text.chars() {
        escape_char(xml, ch);
    }
}

fn inline_string(xml: &mut String, address: &str, style: usize, text: &str) {
    write!(
        xml,
        r#"<c r="{address}" s="{style}" t="inlineStr"><is><t xml:space="preserve">"#
    )
    .unwrap();
    let bytes = text.as_bytes();
    for (offset, ch) in text.char_indices() {
        // Preserve literal SpreadsheetML escape markers as text.
        if ch == '_'
            && bytes.get(offset + 1..offset + 7).is_some_and(|suffix| {
                suffix[0] == b'x'
                    && suffix[1..5].iter().all(u8::is_ascii_hexdigit)
                    && suffix[5] == b'_'
            })
        {
            xml.push_str("_x005F_");
        } else {
            escape_char(xml, ch);
        }
    }
    xml.push_str("</t></is></c>");
}

fn numeric(xml: &mut String, address: &str, style: usize, value: f64) {
    write!(
        xml,
        r#"<c r="{address}" s="{style}" t="n"><v>{value}</v></c>"#
    )
    .unwrap();
}

impl Format {
    fn index(self) -> usize {
        match self {
            Self::Text => 0,
            Self::Number => 1,
            Self::Usd => 2,
            Self::Eur => 3,
            Self::Gbp => 4,
            Self::Percentage => 5,
            Self::Date => 6,
        }
    }
}

impl Theme {
    fn colors(self) -> [&'static str; 4] {
        match self {
            Self::Report => ["163342", "245164", "EDF4F7", "D7E8F1"],
            Self::Tracker => ["17473C", "206455", "EDF6F1", "D6EDE4"],
        }
    }
}

fn style_index(group: usize, format: usize) -> usize {
    4 + group * STYLE_FORMATS + format
}

fn metadata(title: &str) -> String {
    let mut xml = String::from(
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>"#,
    );
    escape(&mut xml, title);
    xml.push_str("</dc:title></cp:coreProperties>");
    xml
}

fn workbook(sheets: &[SheetData<'_>]) -> String {
    let mut xml = format!(
        r#"<workbook xmlns="{NS}" xmlns:r="{OFFICE_REL}"><workbookPr date1904="0"/><bookViews><workbookView activeTab="0"/></bookViews><sheets>"#
    );
    for (index, sheet) in sheets.iter().enumerate() {
        let id = index + 1;
        xml.push_str(r#"<sheet name=""#);
        escape(&mut xml, &sheet.sheet.name);
        write!(xml, r#"" sheetId="{id}" r:id="rIdSheet{id}"/>"#).unwrap();
    }
    xml.push_str("</sheets><definedNames>");
    for (index, sheet) in sheets.iter().enumerate() {
        write!(
            xml,
            r#"<definedName name="_xlnm.Print_Titles" localSheetId="{index}">'"#
        )
        .unwrap();
        escape(&mut xml, &sheet.sheet.name.replace('\'', "''"));
        write!(xml, "'!${HEADER_ROW}:${HEADER_ROW}</definedName>").unwrap();
    }
    xml.push_str(r#"</definedNames><calcPr calcId="191029" calcMode="auto" fullCalcOnLoad="1" forceFullCalc="1"/></workbook>"#);
    xml
}

fn content_types(count: usize) -> String {
    let mut xml = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
<Override PartName="/xl/workbook.xml" ContentType="{MIME}.sheet.main+xml"/>
<Override PartName="/xl/styles.xml" ContentType="{MIME}.styles+xml"/>"#
    );
    for id in 1..=count {
        write!(xml, r#"<Override PartName="/xl/worksheets/sheet{id}.xml" ContentType="{MIME}.worksheet+xml"/>"#).unwrap();
    }
    xml.push_str("</Types>");
    xml
}

fn root_relationships() -> String {
    format!(
        r#"<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rIdWorkbook" Type="{OFFICE_REL}/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rIdCore" Type="{PACKAGE_REL}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    )
}

fn workbook_relationships(count: usize) -> String {
    let mut xml = format!(
        r#"<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rIdStyles" Type="{OFFICE_REL}/styles" Target="styles.xml"/>"#
    );
    for id in 1..=count {
        write!(xml, r#"<Relationship Id="rIdSheet{id}" Type="{OFFICE_REL}/worksheet" Target="worksheets/sheet{id}.xml"/>"#).unwrap();
    }
    xml.push_str("</Relationships>");
    xml
}

fn styles(theme: Theme) -> String {
    let mut xml = format!(r#"<styleSheet xmlns="{NS}"><numFmts count="6">"#);
    for (id, code) in [
        (164, "#,##0.00##"),
        (165, r##""$"#,##0.00;[Red]("$"#,##0.00);"-""##),
        (166, r##""€"#,##0.00;[Red]("€"#,##0.00);"-""##),
        (167, r##""£"#,##0.00;[Red]("£"#,##0.00);"-""##),
        (168, "0.0#%"),
        (169, "yyyy-mm-dd"),
    ] {
        write!(xml, r#"<numFmt numFmtId="{id}" formatCode=""#).unwrap();
        escape(&mut xml, code);
        xml.push_str(r#""/>"#);
    }
    xml.push_str("</numFmts><fonts count=\"5\">");
    for (size, color, bold) in [
        (11, "1C2930", false),
        (20, "FFFFFF", true),
        (11, "FFFFFF", true),
        (11, "224F86", false),
        (11, "172830", true),
    ] {
        xml.push_str("<font>");
        if bold {
            xml.push_str("<b/>");
        }
        write!(xml, r#"<sz val="{size}"/><color rgb="FF{color}"/><name val="Calibri"/><family val="2"/></font>"#).unwrap();
    }
    xml.push_str(r#"</fonts><fills count="6"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>"#);
    for color in theme.colors() {
        write!(xml, r#"<fill><patternFill patternType="solid"><fgColor rgb="FF{color}"/><bgColor indexed="64"/></patternFill></fill>"#).unwrap();
    }
    xml.push_str(r#"</fills><borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border><left/><right/><top style="thin"><color rgb="FF607D85"/></top><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#);
    write!(
        xml,
        r#"<cellXfs count="{}"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
        4 + 3 * STYLE_FORMATS
    )
    .unwrap();
    for (font, fill, alignment) in [(1, 2, "left"), (2, 3, "left"), (2, 3, "right")] {
        write!(xml, r#"<xf numFmtId="0" fontId="{font}" fillId="{fill}" borderId="0" xfId="0" applyFont="1" applyFill="1" applyAlignment="1"><alignment horizontal="{alignment}" vertical="center" wrapText="1"/></xf>"#).unwrap();
    }
    for (group, fill) in [0, 4, 5].into_iter().enumerate() {
        for (index, number_format) in [49, 164, 165, 166, 167, 168, 169, 3]
            .into_iter()
            .enumerate()
        {
            let (font, border) = if group == 2 {
                (4, 1)
            } else if index == 0 {
                (0, 0)
            } else {
                (3, 0)
            };
            let alignment = if index == 0 { "left" } else { "right" };
            write!(xml, r#"<xf numFmtId="{number_format}" fontId="{font}" fillId="{fill}" borderId="{border}" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="{alignment}" vertical="center" wrapText="1"/></xf>"#).unwrap();
        }
    }
    xml.push_str(r#"</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#);
    xml
}

fn col_letter(index: usize) -> char {
    char::from(b'A' + index as u8)
}

fn characters(text: &str) -> usize {
    text.chars()
        .map(|ch| if ch >= '\u{2e80}' { 2 } else { 1 })
        .sum()
}

fn widest_line(text: &str) -> usize {
    text.lines().map(characters).max().unwrap_or(0)
}

fn wrapping_lines(text: &str, width: usize) -> usize {
    text.split('\n')
        .map(|line| characters(line).div_ceil(width).max(1))
        .sum()
}

fn column_widths(sheet: &SheetData<'_>) -> Vec<usize> {
    sheet
        .sheet
        .columns
        .iter()
        .enumerate()
        .map(|(column, settings)| {
            let content = sheet
                .sheet
                .rows
                .iter()
                .map(|row| widest_line(&row[column]))
                .max()
                .unwrap_or(0);
            let label = widest_line(&settings.label) + 4;
            if settings.format == Format::Text {
                (content + 2).max(label).clamp(14, 36)
            } else {
                (content + 6).max(label).clamp(14, 27)
            }
        })
        .collect()
}

fn worksheet(sheet: &SheetData<'_>, title: &str, first: bool) -> String {
    let widths = column_widths(sheet);
    let last_column = col_letter(widths.len() - 1);
    let data_end = HEADER_ROW + sheet.cells.len();
    let last_row = data_end + usize::from(sheet.has_summary());
    let mut xml = format!(
        r#"<worksheet xmlns="{NS}"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><dimension ref="A1:{last_column}{last_row}"/><sheetViews><sheetView showGridLines="0" tabSelected="{}" workbookViewId="0"><pane ySplit="{HEADER_ROW}" topLeftCell="A{FIRST_DATA_ROW}" activePane="bottomLeft" state="frozen"/><selection pane="bottomLeft" activeCell="A{FIRST_DATA_ROW}" sqref="A{FIRST_DATA_ROW}"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="17"/><cols>"#,
        u8::from(first)
    );
    for (index, width) in widths.iter().enumerate() {
        let position = index + 1;
        write!(
            xml,
            r#"<col min="{position}" max="{position}" width="{width}" customWidth="1"/>"#
        )
        .unwrap();
    }
    let title_height =
        26 * wrapping_lines(title, (widths.iter().sum::<usize>() * 2 / 3).max(1)) + 8;
    write!(
        xml,
        r#"</cols><sheetData><row r="1" ht="{title_height}" customHeight="1">"#
    )
    .unwrap();
    inline_string(&mut xml, "A1", 1, title);
    for index in 1..widths.len() {
        write!(xml, r#"<c r="{}1" s="1"/>"#, col_letter(index)).unwrap();
    }
    let header_lines = sheet
        .sheet
        .columns
        .iter()
        .zip(&widths)
        .map(|(column, width)| wrapping_lines(&column.label, width - 3))
        .max()
        .unwrap_or(1);
    let header_height = 16 * header_lines + 6;
    write!(xml, r#"</row><row r="2" ht="9" customHeight="1"/><row r="{HEADER_ROW}" ht="{header_height}" customHeight="1">"#).unwrap();
    for (index, column) in sheet.sheet.columns.iter().enumerate() {
        let address = format!("{}{HEADER_ROW}", col_letter(index));
        let style = if column.format == Format::Text { 2 } else { 3 };
        inline_string(&mut xml, &address, style, &column.label);
    }
    xml.push_str("</row>");

    for (index, row) in sheet.cells.iter().enumerate() {
        let coord = FIRST_DATA_ROW + index;
        let height = row
            .iter()
            .zip(&widths)
            .filter_map(|(value, width)| match value {
                Cell::Text(text) => Some(wrapping_lines(text, width - 2)),
                _ => None,
            })
            .max()
            .unwrap_or(1);
        let height = (14 * height + 5).min(404);
        write!(xml, r#"<row r="{coord}" ht="{height}" customHeight="1">"#).unwrap();
        for (column, value) in row.iter().enumerate() {
            let address = format!("{}{coord}", col_letter(column));
            let style = style_index(index % 2, sheet.sheet.columns[column].format.index());
            match value {
                Cell::Blank => write!(xml, r#"<c r="{address}" s="{style}"/>"#).unwrap(),
                Cell::Text(text) => inline_string(&mut xml, &address, style, text),
                Cell::Number(value) => numeric(&mut xml, &address, style, *value),
            }
        }
        xml.push_str("</row>");
    }
    if sheet.has_summary() {
        summary_row(&mut xml, sheet, data_end);
    }
    write!(
        xml,
        r#"</sheetData><autoFilter ref="A{HEADER_ROW}:{last_column}{data_end}"/>"#
    )
    .unwrap();
    if widths.len() > 1 {
        write!(
            xml,
            r#"<mergeCells count="1"><mergeCell ref="A1:{last_column}1"/></mergeCells>"#
        )
        .unwrap();
    }
    xml.push_str(r#"<pageMargins left="0.35" right="0.35" top="0.4" bottom="0.4" header="0.15" footer="0.2"/><pageSetup paperSize="9" orientation="landscape" fitToWidth="1" fitToHeight="0"/><headerFooter><oddFooter>&amp;R&amp;P</oddFooter></headerFooter></worksheet>"#);
    xml
}

fn summary_row(xml: &mut String, sheet: &SheetData<'_>, last_data: usize) {
    let row = last_data + 1;
    write!(xml, r#"<row r="{row}" ht="22" customHeight="1">"#).unwrap();
    for (index, column) in sheet.sheet.columns.iter().enumerate() {
        let letter = col_letter(index);
        let address = format!("{letter}{row}");
        if column.summary == Summary::None {
            let style = style_index(2, 0);
            if index == 0 {
                inline_string(xml, &address, style, "Summary");
            } else {
                write!(xml, r#"<c r="{address}" s="{style}"/>"#).unwrap();
            }
            continue;
        }
        let range = format!("{letter}{FIRST_DATA_ROW}:{letter}{last_data}");
        let formula = match column.summary {
            Summary::Sum => format!("SUM({range})"),
            Summary::Average => format!("IF(COUNT({range})=0,0,AVERAGE({range}))"),
            Summary::Count => format!("COUNTA({range})"),
            Summary::None => unreachable!(),
        };
        let format = if column.summary == Summary::Count {
            COUNT_FORMAT
        } else {
            column.format.index()
        };
        let style = style_index(2, format);
        let cached = sheet.summary(index);
        write!(
            xml,
            r#"<c r="{address}" s="{style}" t="n"><f>{formula}</f><v>{cached}</v></c>"#
        )
        .unwrap();
    }
    xml.push_str("</row>");
}
