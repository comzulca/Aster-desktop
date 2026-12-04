//! A closed workbook contract. Only validated data and template-produced
//! same-sheet summaries reach the spreadsheet encoder.
#[path = "excel_workbook/spreadsheetml.rs"]
mod spreadsheetml;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const INVALID: &str = "excel_workbook_invalid";
const MAX_SHEETS: usize = 6;
const MAX_COLUMNS: usize = 12;
const MAX_ROWS: usize = 240;
const MAX_CELLS: usize = 6_000;
const MAX_TEXT_UNITS: usize = 100_000;
const FIRST_DATA_ROW: usize = 4;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkbookExport {
    version: u32,
    title: String,
    theme: Theme,
    sheets: Vec<Worksheet>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Report,
    Tracker,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Worksheet {
    name: String,
    columns: Vec<Column>,
    rows: Vec<Vec<String>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Column {
    label: String,
    format: Format,
    summary: Summary,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Text,
    Number,
    Usd,
    Eur,
    Gbp,
    Percentage,
    Date,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Summary {
    None,
    Sum,
    Average,
    Count,
}

#[derive(Clone, Copy)]
enum Cell<'a> {
    Blank,
    Text(&'a str),
    Number(f64),
}

struct SheetData<'a> {
    sheet: &'a Worksheet,
    cells: Vec<Vec<Cell<'a>>>,
}

impl WorkbookExport {
    pub(crate) fn archive(&self) -> Result<Vec<u8>> {
        let sheets = self.admit()?;
        spreadsheetml::archive(self, &sheets).ok_or(INVALID)
    }

    fn admit(&self) -> Result<Vec<SheetData<'_>>> {
        if self.version != 1 || !(1..=MAX_SHEETS).contains(&self.sheets.len()) {
            return Err(INVALID);
        }
        let mut text_units = one_line(&self.title, 120)?;
        let mut cell_count = 0;
        let mut sheet_names = HashSet::new();
        let mut output = Vec::with_capacity(self.sheets.len());
        for sheet in &self.sheets {
            text_units += sheet_name(&sheet.name)?;
            if !sheet_names.insert(sheet.name.to_lowercase())
                || !(1..=MAX_COLUMNS).contains(&sheet.columns.len())
                || sheet.rows.len() > MAX_ROWS
            {
                return Err(INVALID);
            }
            let mut labels = HashSet::new();
            for column in &sheet.columns {
                text_units += one_line(&column.label, 64)?;
                if !labels.insert(column.label.to_lowercase())
                    || (matches!(column.summary, Summary::Sum | Summary::Average)
                        && matches!(column.format, Format::Text | Format::Date))
                {
                    return Err(INVALID);
                }
            }
            if text_units > MAX_TEXT_UNITS {
                return Err(INVALID);
            }
            cell_count += sheet.columns.len() * sheet.rows.len();
            if cell_count > MAX_CELLS {
                return Err(INVALID);
            }
            let mut cells = Vec::with_capacity(sheet.rows.len());
            for row in &sheet.rows {
                if row.len() != sheet.columns.len() {
                    return Err(INVALID);
                }
                let mut typed_row = Vec::with_capacity(row.len());
                for (value, column) in row.iter().zip(&sheet.columns) {
                    text_units += text_length(value, 240, column.format == Format::Text)?;
                    if text_units > MAX_TEXT_UNITS {
                        return Err(INVALID);
                    }
                    typed_row.push(parse_cell(value, column.format)?);
                }
                cells.push(typed_row);
            }
            output.push(SheetData { sheet, cells });
        }
        Ok(output)
    }
}

fn text_length(value: &str, max: usize, multiline: bool) -> Result<usize> {
    if value.len() > max * 3
        || value.chars().any(|ch| {
            matches!(ch, '\u{fffe}' | '\u{ffff}')
                || (ch.is_control() && !(multiline && matches!(ch, '\n' | '\t')))
        })
    {
        return Err(INVALID);
    }
    let units = value.encode_utf16().count();
    if units > max {
        return Err(INVALID);
    }
    Ok(units)
}

fn one_line(value: &str, max: usize) -> Result<usize> {
    if value.is_empty() || value.trim() != value {
        return Err(INVALID);
    }
    text_length(value, max, false)
}

fn sheet_name(value: &str) -> Result<usize> {
    let size = one_line(value, 31)?;
    if value.contains(['/', '\\', '?', '*', ':', '[', ']'])
        || value.starts_with('\'')
        || value.ends_with('\'')
        || value.eq_ignore_ascii_case("history")
    {
        return Err(INVALID);
    }
    Ok(size)
}

fn ascii_digits(value: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn decimal(value: &str, percent: bool) -> Result<f64> {
    let number = if percent {
        value.strip_suffix('%').unwrap_or(value)
    } else {
        value
    };
    let unsigned = number.strip_prefix('-').unwrap_or(number);
    let (integer, fraction) = unsigned
        .split_once('.')
        .map_or((unsigned, None), |(integer, fraction)| {
            (integer, Some(fraction))
        });
    if !ascii_digits(integer, 1, 11)
        || (integer.len() > 1 && integer.starts_with('0'))
        || fraction.is_some_and(|text| !ascii_digits(text, 1, 4))
    {
        return Err(INVALID);
    }
    let value: f64 = number.parse().map_err(|_| INVALID)?;
    Ok(if percent { value / 100.0 } else { value })
}

fn date_serial(value: &str) -> Result<f64> {
    let mut fields = value.split('-');
    let year = fields
        .next()
        .filter(|value| ascii_digits(value, 4, 4))
        .ok_or(INVALID)?;
    let month = fields
        .next()
        .filter(|value| ascii_digits(value, 2, 2))
        .ok_or(INVALID)?;
    let day = fields
        .next()
        .filter(|value| ascii_digits(value, 2, 2))
        .ok_or(INVALID)?;
    if fields.next().is_some() {
        return Err(INVALID);
    }
    let year: u32 = year.parse().map_err(|_| INVALID)?;
    let month: usize = month.parse().map_err(|_| INVALID)?;
    let day: u32 = day.parse().map_err(|_| INVALID)?;
    if year < 1900 || !(1..=12).contains(&month) {
        return Err(INVALID);
    }
    let leap = u32::from(
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)),
    );
    let months = [31, 28 + leap, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=months[month - 1]).contains(&day) {
        return Err(INVALID);
    }
    let before_year = |y: u32| 365 * y + y / 4 - y / 100 + y / 400;
    let days =
        before_year(year - 1) - before_year(1899) + months[..month - 1].iter().sum::<u32>() + day;
    // Excel's 1900 date system reserves serial 60 for its compatibility leap day.
    Ok(f64::from(days + u32::from(days >= 60)))
}

fn parse_cell(value: &str, format: Format) -> Result<Cell<'_>> {
    if value.is_empty() {
        return Ok(Cell::Blank);
    }
    Ok(match format {
        Format::Text => Cell::Text(value),
        Format::Date => Cell::Number(date_serial(value)?),
        _ => Cell::Number(decimal(value, format == Format::Percentage)?),
    })
}

impl SheetData<'_> {
    fn has_summary(&self) -> bool {
        !self.cells.is_empty()
            && self
                .sheet
                .columns
                .iter()
                .any(|column| column.summary != Summary::None)
    }

    fn summary(&self, index: usize) -> f64 {
        let column = &self.sheet.columns[index];
        if column.summary == Summary::Count {
            return self
                .cells
                .iter()
                .filter(|row| !matches!(row[index], Cell::Blank))
                .count() as f64;
        }
        let mut sum = 0.0;
        let mut count = 0;
        for row in &self.cells {
            if let Cell::Number(value) = row[index] {
                sum += value;
                count += 1;
            }
        }
        if column.summary == Summary::Average && count > 0 {
            sum / f64::from(count)
        } else {
            sum
        }
    }
}

#[cfg(test)]
#[path = "excel_workbook/tests.rs"]
mod tests;
