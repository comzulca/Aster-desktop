//! Bounded, template-owned WordprocessingML. The export contract contains
//! document structure and text only. Rust owns XML, relationship and ZIP names.

use crate::office_package as zip;

use serde::{Deserialize, Serialize};
use std::fmt::Write;

const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MIME_PREFIX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const MARGIN: u32 = 1080;
const TOP_MARGIN: u32 = 1094;
const MAX_LINES: usize = 600;
const MAX_BODY: usize = 32_000;
const INVALID: &str = "word_document_invalid";

type Runs = Vec<Run>;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WordExport {
    version: u32,
    title: String,
    subtitle: String,
    author: String,
    paper: Paper,
    theme: Theme,
    blocks: Vec<Block>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Paper {
    A4,
    Letter,
}

impl Paper {
    fn dimensions(self) -> (u32, u32) {
        match self {
            Self::A4 => (11_906, 16_838),
            Self::Letter => (12_240, 15_840),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Report,
    Brief,
}

impl Theme {
    fn colors(self) -> (&'static str, &'static str) {
        match self {
            Self::Report => ("184664", "EEF4F7"),
            Self::Brief => ("16554D", "EDF6F4"),
        }
    }

    fn title_size(self) -> u32 {
        match self {
            Self::Report => 60,
            Self::Brief => 52,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Block {
    Paragraph {
        runs: Runs,
    },
    Heading {
        level: u8,
        runs: Runs,
    },
    List {
        ordered: bool,
        start: u32,
        items: Vec<Runs>,
    },
    Table {
        headers: Vec<Runs>,
        alignments: Vec<Alignment>,
        rows: Vec<Vec<Runs>>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Alignment {
    Left,
    Centre,
    Right,
}

impl Alignment {
    fn word(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Centre => "center",
            Self::Right => "right",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    kind: RunKind,
    text: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum RunKind {
    Text,
    Bold,
    Code,
}

fn valid_text(text: &str, limit: usize, tabs: bool) -> bool {
    text.len() <= limit * 3
        && text.encode_utf16().count() <= limit
        && !text.chars().any(|ch| {
            matches!(ch, '\u{fffe}' | '\u{ffff}') || (ch.is_control() && !(tabs && ch == '\t'))
        })
}

#[derive(Default)]
struct TextBudget {
    units: usize,
    runs: usize,
    lines: usize,
}

impl TextBudget {
    fn admit(&mut self, runs: &[Run], cap: usize, optional: bool) -> Result<(), &'static str> {
        self.runs += runs.len();
        if self.runs > MAX_BODY / 2 || (!optional && runs.is_empty()) {
            return Err(INVALID);
        }
        let mut units = 0;
        for run in runs {
            if run.text.is_empty() || !valid_text(&run.text, cap, true) {
                return Err(INVALID);
            }
            units += run.text.encode_utf16().count();
            if units > cap || self.units + units > MAX_BODY {
                return Err(INVALID);
            }
        }
        self.units += units;
        Ok(())
    }
}

impl WordExport {
    fn validate(&self) -> Result<(), &'static str> {
        if self.version != 1
            || self.title.trim().is_empty()
            || !valid_text(&self.title, 160, false)
            || !valid_text(&self.subtitle, 240, false)
            || !valid_text(&self.author, 120, false)
            || !(1..=200).contains(&self.blocks.len())
        {
            return Err(INVALID);
        }
        let mut budget = TextBudget::default();
        for block in &self.blocks {
            budget.lines += match block {
                Block::Paragraph { runs } => {
                    budget.admit(runs, MAX_BODY, false)?;
                    1
                }
                Block::Heading { level: 2 | 3, runs } => {
                    budget.admit(runs, 180, false)?;
                    1
                }
                Block::List {
                    ordered,
                    start,
                    items,
                } if (1..=999).contains(start)
                    && (*ordered || *start == 1)
                    && (1..=MAX_LINES).contains(&items.len()) =>
                {
                    for item in items {
                        budget.admit(item, MAX_BODY, false)?;
                    }
                    items.len()
                }
                Block::Table {
                    headers,
                    alignments,
                    rows,
                } if (1..=6).contains(&headers.len())
                    && alignments.len() == headers.len()
                    && rows.len() <= 150 =>
                {
                    for header in headers {
                        budget.admit(header, 160, false)?;
                    }
                    for row in rows {
                        if row.len() != headers.len() {
                            return Err(INVALID);
                        }
                        for cell in row {
                            budget.admit(cell, 160, true)?;
                        }
                    }
                    rows.len() + 2
                }
                _ => return Err(INVALID),
            };
            if budget.lines > MAX_LINES {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    pub(crate) fn archive(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let (document, numbering) = self.document_parts();
        zip::store(&[
            ("[Content_Types].xml", &content_types()),
            ("_rels/.rels", &root_relationships()),
            ("docProps/core.xml", &self.metadata()),
            ("word/document.xml", &document),
            ("word/_rels/document.xml.rels", &document_relationships()),
            ("word/styles.xml", &styles(self.theme)),
            ("word/numbering.xml", &numbering),
            ("word/footer1.xml", &footer()),
        ])
        .ok_or(INVALID)
    }

    fn metadata(&self) -> String {
        let mut xml = String::from(
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
        );
        for (tag, text) in [
            ("title", &self.title),
            ("subject", &self.subtitle),
            ("creator", &self.author),
        ] {
            if !text.is_empty() {
                write!(xml, "<dc:{tag}>").unwrap();
                escape(&mut xml, text);
                write!(xml, "</dc:{tag}>").unwrap();
            }
        }
        xml.push_str("</cp:coreProperties>");
        xml
    }

    fn document_parts(&self) -> (String, String) {
        let mut xml = format!(r#"<w:document xmlns:w="{WORD_NS}" xmlns:r="{OFFICE_REL}"><w:body>"#);
        let mut numbering = numbering_start();
        let mut list_id = 0;
        let (width, height) = self.paper.dimensions();
        let (accent, _) = self.theme.colors();
        let last = if !self.author.is_empty() {
            "Author"
        } else if !self.subtitle.is_empty() {
            "Subtitle"
        } else {
            "Title"
        };
        for (style, text) in [
            ("Title", &self.title),
            ("Subtitle", &self.subtitle),
            ("Author", &self.author),
        ] {
            if text.is_empty() {
                continue;
            }
            write!(xml, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>"#).unwrap();
            if style == last {
                write!(xml, r#"<w:pBdr><w:bottom w:val="single" w:sz="12" w:space="7" w:color="{accent}"/></w:pBdr>"#).unwrap();
            }
            xml.push_str("</w:pPr>");
            run(&mut xml, &RunKind::Text, text);
            xml.push_str("</w:p>");
        }

        for block in &self.blocks {
            match block {
                Block::Paragraph { runs } => paragraph(&mut xml, runs, ""),
                Block::Heading { level, runs } => {
                    let style = if *level == 2 { "Heading1" } else { "Heading2" };
                    paragraph(&mut xml, runs, &format!(r#"<w:pStyle w:val="{style}"/>"#));
                }
                Block::List {
                    ordered,
                    start,
                    items,
                } => {
                    list_id += 1;
                    let abstract_id = u8::from(*ordered);
                    write!(numbering, r#"<w:num w:numId="{list_id}"><w:abstractNumId w:val="{abstract_id}"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#).unwrap();
                    let properties = format!(
                        r#"<w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{list_id}"/></w:numPr>"#
                    );
                    for item in items {
                        paragraph(&mut xml, item, &properties);
                    }
                }
                Block::Table {
                    headers,
                    alignments,
                    rows,
                } => table(
                    &mut xml,
                    self.theme,
                    width - MARGIN * 2,
                    headers,
                    alignments,
                    rows,
                ),
            }
        }
        write!(xml, r#"<w:sectPr><w:footerReference w:type="default" r:id="rIdFooter"/><w:pgSz w:w="{width}" w:h="{height}"/><w:pgMar w:top="{TOP_MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="540" w:footer="560" w:gutter="0"/></w:sectPr></w:body></w:document>"#).unwrap();
        numbering.push_str("</w:numbering>");
        (xml, numbering)
    }
}

fn escape(xml: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            _ => xml.push(ch),
        }
    }
}

fn run(xml: &mut String, kind: &RunKind, text: &str) {
    xml.push_str("<w:r>");
    match kind {
        RunKind::Text => {}
        RunKind::Bold => xml.push_str("<w:rPr><w:b/></w:rPr>"),
        RunKind::Code => xml.push_str(r#"<w:rPr><w:rStyle w:val="AsterCode"/></w:rPr>"#),
    }
    for (index, piece) in text.split('\t').enumerate() {
        if index > 0 {
            xml.push_str("<w:tab/>");
        }
        if !piece.is_empty() {
            xml.push_str(r#"<w:t xml:space="preserve">"#);
            escape(xml, piece);
            xml.push_str("</w:t>");
        }
    }
    xml.push_str("</w:r>");
}

fn paragraph(xml: &mut String, runs: &[Run], properties: &str) {
    xml.push_str("<w:p>");
    if !properties.is_empty() {
        write!(xml, "<w:pPr>{properties}</w:pPr>").unwrap();
    }
    for value in runs {
        run(xml, &value.kind, &value.text);
    }
    xml.push_str("</w:p>");
}

fn table(
    xml: &mut String,
    theme: Theme,
    width: u32,
    headers: &[Runs],
    alignments: &[Alignment],
    rows: &[Vec<Runs>],
) {
    let (accent, tint) = theme.colors();
    let count = headers.len() as u32;
    let columns: Vec<_> = (0..count)
        .map(|index| width / count + u32::from(index < width % count))
        .collect();
    write!(
        xml,
        r#"<w:tbl><w:tblPr><w:tblW w:w="{width}" w:type="dxa"/><w:tblBorders>"#
    )
    .unwrap();
    for border in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        write!(
            xml,
            r#"<w:{border} w:val="single" w:sz="4" w:color="CBD7DF"/>"#
        )
        .unwrap();
    }
    xml.push_str(r#"</w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="55" w:type="dxa"/><w:left w:w="105" w:type="dxa"/><w:bottom w:w="55" w:type="dxa"/><w:right w:w="105" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#);
    for column in &columns {
        write!(xml, r#"<w:gridCol w:w="{column}"/>"#).unwrap();
    }
    xml.push_str("</w:tblGrid>");
    for (index, cells) in std::iter::once(headers)
        .chain(rows.iter().map(Vec::as_slice))
        .enumerate()
    {
        let (style, fill) = match index {
            0 => ("AsterTableHeader", Some(accent)),
            even if even % 2 == 0 => ("AsterTableCell", Some(tint)),
            _ => ("AsterTableCell", None),
        };
        xml.push_str("<w:tr><w:trPr><w:cantSplit/>");
        if index == 0 {
            xml.push_str("<w:tblHeader/>");
        }
        xml.push_str("</w:trPr>");
        for ((cell, align), column) in cells.iter().zip(alignments).zip(&columns) {
            write!(xml, r#"<w:tc><w:tcPr><w:tcW w:w="{column}" w:type="dxa"/>"#).unwrap();
            if let Some(color) = fill {
                write!(
                    xml,
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="{color}"/>"#
                )
                .unwrap();
            }
            xml.push_str("</w:tcPr>");
            paragraph(
                xml,
                cell,
                &format!(
                    r#"<w:pStyle w:val="{style}"/><w:jc w:val="{}"/>"#,
                    align.word()
                ),
            );
            xml.push_str("</w:tc>");
        }
        xml.push_str("</w:tr>");
    }
    xml.push_str("</w:tbl>");
}

fn styles(theme: Theme) -> String {
    let (accent, _) = theme.colors();
    let title_size = theme.title_size();
    format!(
        r#"<w:styles xmlns:w="{WORD_NS}">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:color w:val="1C2632"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl/><w:spacing w:after="140" w:line="286" w:lineRule="auto"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:after="190" w:line="242" w:lineRule="auto"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/><w:sz w:val="{title_size}"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:after="155"/></w:pPr><w:rPr><w:color w:val="4C5D6A"/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Author"><w:name w:val="Author"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:after="325"/></w:pPr><w:rPr><w:color w:val="4C5D6A"/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="280" w:after="105"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="190" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="90"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="AsterTableCell"><w:name w:val="Table body"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="264" w:lineRule="auto"/></w:pPr><w:rPr><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="AsterTableHeader"><w:name w:val="Table header"/><w:basedOn w:val="AsterTableCell"/><w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0"/><w:jc w:val="right"/></w:pPr><w:rPr><w:color w:val="4C5D6A"/><w:sz w:val="18"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="AsterCode"><w:name w:val="Inline code"/><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas"/></w:rPr></w:style>
</w:styles>"#
    )
}

fn numbering_start() -> String {
    let mut xml = format!(r#"<w:numbering xmlns:w="{WORD_NS}">"#);
    for (id, format, text) in [(0, "bullet", "•"), (1, "decimal", "%1.")] {
        write!(xml, r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="singleLevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:tabs><w:tab w:val="num" w:pos="530"/></w:tabs><w:ind w:left="530" w:hanging="285"/></w:pPr></w:lvl></w:abstractNum>"#).unwrap();
    }
    xml
}

fn footer() -> String {
    format!(
        r#"<w:ftr xmlns:w="{WORD_NS}"><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr><w:fldSimple w:instr="PAGE"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>"#
    )
}

fn content_types() -> String {
    format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
<Override PartName="/word/document.xml" ContentType="{MIME_PREFIX}.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="{MIME_PREFIX}.styles+xml"/>
<Override PartName="/word/numbering.xml" ContentType="{MIME_PREFIX}.numbering+xml"/>
<Override PartName="/word/footer1.xml" ContentType="{MIME_PREFIX}.footer+xml"/>
</Types>"#
    )
}

fn root_relationships() -> String {
    format!(
        r#"<Relationships xmlns="{PKG_REL}"><Relationship Id="rIdDocument" Type="{OFFICE_REL}/officeDocument" Target="word/document.xml"/><Relationship Id="rIdCore" Type="{PKG_REL}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    )
}

fn document_relationships() -> String {
    format!(
        r#"<Relationships xmlns="{PKG_REL}"><Relationship Id="rIdStyles" Type="{OFFICE_REL}/styles" Target="styles.xml"/><Relationship Id="rIdNumbering" Type="{OFFICE_REL}/numbering" Target="numbering.xml"/><Relationship Id="rIdFooter" Type="{OFFICE_REL}/footer" Target="footer1.xml"/></Relationships>"#
    )
}

#[cfg(test)]
#[path = "word_document/tests.rs"]
mod tests;
