export const WORKBOOK_LIMITS = {
  title: 120, sheetName: 31, sheets: 6, columns: 12, rows: 240,
  label: 64, cell: 240, cells: 6_000, text: 100_000, source: 110_000,
} as const;

export const FORMATS = [
  ['text', 'Text'], ['number', 'Number'], ['usd', 'Currency · USD'],
  ['eur', 'Currency · EUR'], ['gbp', 'Currency · GBP'],
  ['percentage', 'Percentage'], ['date', 'Date · YYYY-MM-DD'],
] as const;
export const SUMMARIES = [
  ['none', 'None'], ['sum', 'Sum'], ['average', 'Average'], ['count', 'Count'],
] as const;

export type CellFormat = typeof FORMATS[number][0];
export type Summary = typeof SUMMARIES[number][0];
type Theme = 'report' | 'tracker';
type ColumnSettings = { format: CellFormat; summary: Summary };
export type Column = ColumnSettings & { label: string };
export type SheetDraft = { id: number; name: string; source: string; settings: Record<string, ColumnSettings> };
export type WorkbookDraft = { title: string; theme: Theme; sheets: SheetDraft[] };
export type Worksheet = { name: string; columns: Column[]; rows: string[][] };
export type WorkbookExport = { version: 1; title: string; theme: Theme; sheets: Worksheet[] };

type Result<T> = { ok: true; value: T } | { ok: false; error: string };
const error = (message: string): Result<never> => ({ ok: false, error: message });
const invalidText = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\uD800-\uDFFF\uFFFE\uFFFF]/u;
const none: ColumnSettings = { format: 'text', summary: 'none' };

export const blankSheet = (id: number, name = 'Sheet ' + id): SheetDraft => ({
  id, name, source: '', settings: {},
});

// Clipboard TSV encloses fields containing tabs or line breaks in quotes.
// A second quote escapes a quote inside that field.
export function parseTable(source: string): Result<{ labels: string[]; rows: string[][] }> {
  if (source.length > WORKBOOK_LIMITS.source || invalidText.test(source.replace(/\r/g, ''))) {
    return error('Use tab-separated text within the sheet limit.');
  }
  const text = source.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
  const records: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let state: 'start' | 'literal' | 'quoted' | 'closed' = 'start';
  for (let index = 0; index < text.length; index++) {
    const ch = text[index];
    if (state === 'quoted') {
      if (ch === '"' && text[index + 1] === '"') {
        cell += '"';
        index++;
      } else if (ch === '"') {
        state = 'closed';
      } else {
        cell += ch;
      }
    } else if (ch === '\t' || ch === '\n') {
      row.push(cell);
      if (row.length > WORKBOOK_LIMITS.columns) return error('Use up to 12 columns per sheet.');
      cell = '';
      state = 'start';
      if (ch === '\n') {
        records.push(row);
        if (records.length > WORKBOOK_LIMITS.rows + 1) return error('Use up to 240 data rows per sheet.');
        row = [];
      }
    } else if (state === 'closed') {
      return error('Separate quoted fields with a tab or line break.');
    } else if (state === 'start' && ch === '"') {
      state = 'quoted';
    } else {
      cell += ch;
      state = 'literal';
    }
    if (cell.length > WORKBOOK_LIMITS.cell) return error('Keep each cell within 240 characters.');
  }
  if (state === 'quoted') return error('Close the quotes around the last field.');
  if (row.length || state !== 'start') {
    row.push(cell);
    records.push(row);
  }
  if (records.length > WORKBOOK_LIMITS.rows + 1) return error('Use up to 240 data rows per sheet.');
  const [header = [], ...body] = records;
  const labels = header.map(label => label.trim());
  if (labels.length > WORKBOOK_LIMITS.columns) return error('Use up to 12 columns per sheet.');
  if (!labels.length || labels.some(label => !label || label.length > WORKBOOK_LIMITS.label || /[\t\n]/.test(label))) {
    return error('Enter a name of up to 64 characters for every column in the first row.');
  }
  if (new Set(labels.map(label => label.toLowerCase())).size !== labels.length) {
    return error('Give each column a distinct name.');
  }
  const tooWide = body.findIndex(cells => cells.length > labels.length);
  if (tooWide >= 0) return error(`Input row ${tooWide + 2} has more values than column names.`);
  const rows = body.map(cells => labels.map((_, index) => cells[index] ?? ''));
  return { ok: true, value: { labels, rows } };
}

export function columnSettings(sheet: SheetDraft, label: string): ColumnSettings {
  const key = label.toLowerCase();
  return Object.hasOwn(sheet.settings, key) ? sheet.settings[key] : none;
}

export function validSummary(format: CellFormat, summary: Summary): boolean {
  return summary === 'none' || summary === 'count' || (format !== 'text' && format !== 'date');
}

function rawNumber(value: string, format: CellFormat): number | null {
  const percent = format === 'percentage';
  const literal = percent && value.endsWith('%') ? value.slice(0, -1) : value;
  if (!/^-?(?:0|[1-9][0-9]{0,10})(?:\.[0-9]{1,4})?$/.test(literal)) return null;
  const number = Number(literal);
  return percent ? number / 100 : number;
}

function validDate(value: string): boolean {
  if (!/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)) return false;
  const [year, month, day] = value.split('-').map(Number);
  if (year < 1900) return false;
  const parsed = new Date(Date.UTC(year, month - 1, day));
  return parsed.getUTCFullYear() === year && parsed.getUTCMonth() === month - 1 && parsed.getUTCDate() === day;
}

export function compileWorkbook(draft: WorkbookDraft): Result<WorkbookExport> {
  const title = draft.title.trim();
  if (!title || title.length > WORKBOOK_LIMITS.title || /[\t\n]/.test(title) || invalidText.test(title)) {
    return error('Enter a workbook title of up to 120 characters.');
  }
  if (!draft.sheets.length || draft.sheets.length > WORKBOOK_LIMITS.sheets) {
    return error('Use one to six worksheets.');
  }
  const labels = new Set<string>();
  const output: Worksheet[] = [];
  let textUnits = title.length;
  let cells = 0;
  for (const sheet of draft.sheets) {
    const name = sheet.name.trim();
    const key = name.toLowerCase();
    if (!name || name.length > WORKBOOK_LIMITS.sheetName || invalidText.test(name) || /[\t\n\\/?*:[\]]/.test(name) ||
        name.startsWith("'") || name.endsWith("'") || key === 'history' || labels.has(key)) {
      return error('Give every worksheet a distinct valid Excel name of up to 31 characters.');
    }
    labels.add(key);
    const table = parseTable(sheet.source);
    if (!table.ok) return error(`${name}. ${table.error}`);
    const columns = table.value.labels.map(label => ({ label, ...columnSettings(sheet, label) }));
    if (columns.some(column => !validSummary(column.format, column.summary))) {
      return error(`${name}. Select a summary supported by the column format.`);
    }
    const rows: string[][] = [];
    textUnits += name.length + columns.reduce((sum, column) => sum + column.label.length, 0);
    cells += columns.length * table.value.rows.length;
    for (const [index, row] of table.value.rows.entries()) {
      const next: string[] = [];
      for (const [position, value] of row.entries()) {
        const { label, format } = columns[position];
        const typed = format === 'text' ? value : value.trim();
        if (typed && format !== 'text' && (format === 'date' ? !validDate(typed) : rawNumber(typed, format) === null)) {
          return error(`${name}, input row ${index + 2}, ${label}. Enter a valid ${format === 'date' ? 'YYYY-MM-DD date' : 'number with a decimal point when needed'}.`);
        }
        next.push(typed);
        textUnits += typed.length;
      }
      rows.push(next);
    }
    if (cells > WORKBOOK_LIMITS.cells || textUnits > WORKBOOK_LIMITS.text) {
      return error('Use up to 6,000 data cells and 100,000 characters per workbook.');
    }
    output.push({ name, columns, rows });
  }
  return { ok: true, value: { version: 1, title, theme: draft.theme, sheets: output } };
}

const formats: Partial<Record<CellFormat, Intl.NumberFormat>> = {
  number: new Intl.NumberFormat('en-GB', { minimumFractionDigits: 2, maximumFractionDigits: 4 }),
  usd: new Intl.NumberFormat('en-GB', { style: 'currency', currency: 'USD' }),
  eur: new Intl.NumberFormat('en-GB', { style: 'currency', currency: 'EUR' }),
  gbp: new Intl.NumberFormat('en-GB', { style: 'currency', currency: 'GBP' }),
  percentage: new Intl.NumberFormat('en-GB', { style: 'percent', minimumFractionDigits: 1, maximumFractionDigits: 2 }),
};

function displayNumber(value: number, format: CellFormat): string {
  const numberFormat = formats[format];
  if (!numberFormat) return String(value);
  if (format === 'usd' || format === 'eur' || format === 'gbp') {
    if (value === 0) return '–';
    return value < 0 ? `(${numberFormat.format(-value)})` : numberFormat.format(value);
  }
  return numberFormat.format(value);
}

export function displayCell(value: string, format: CellFormat): string {
  const number = rawNumber(value, format);
  return number !== null && formats[format] ? displayNumber(number, format) : value;
}

export function displaySummary(sheet: Worksheet, index: number): string {
  const { format, summary } = sheet.columns[index];
  if (summary === 'none') return index === 0 ? 'Summary' : '';
  const values = sheet.rows.map(row => row[index]).filter(value => value !== '');
  if (summary === 'count') return values.length.toLocaleString('en-GB');
  const sum = values.reduce((total, value) => total + (rawNumber(value, format) ?? 0), 0);
  return displayNumber(summary === 'average' && values.length ? sum / values.length : sum, format);
}
