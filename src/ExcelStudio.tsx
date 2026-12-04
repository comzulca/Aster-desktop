import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  blankSheet, columnSettings, compileWorkbook, displayCell, displaySummary,
  FORMATS, parseTable, SUMMARIES, validSummary, WORKBOOK_LIMITS,
} from './excel-workbook';
import type { CellFormat, SheetDraft, Summary, WorkbookDraft, WorkbookExport, Worksheet } from './excel-workbook';
import type { Bridge } from './types';
import './excel-studio.css';

export const EXCEL_STUDIO_NAME = 'Excel Studio';
export const EXCEL_STUDIO_DESCRIPTION = 'Compose and format editable Excel workbooks.';

const errors: Record<string, string> = {
  excel_file_exists: 'That filename is already in use. Export again and choose a new name.',
  excel_destination_denied: 'Choose a new .xlsx file in a local Windows folder.',
  excel_workbook_invalid: 'The workbook could not be exported. Review the data and update the preview.',
  excel_export_unavailable: 'Excel export requires the Aster Windows host.',
  native_review_unavailable: 'The Windows export review could not be opened.',
  native_review_expired: 'The export review expired. Export again to review the current workbook.',
  native_dialog_busy: 'Finish the open Windows dialogue before exporting.',
};

function SheetPreview({ title, sheet, theme }: { title: string; sheet: Worksheet; theme: WorkbookExport['theme'] }) {
  const summaries = sheet.rows.length > 0 && sheet.columns.some(column => column.summary !== 'none');
  return <div className={`excel-grid-wrap ${theme}`} tabIndex={0} role="region" aria-label={`Worksheet preview for ${sheet.name}`}>
    <table className="excel-grid">
      <caption><strong dir="auto">{title}</strong><span dir="auto">{sheet.name}</span></caption>
      <thead><tr>{sheet.columns.map(column => <th key={column.label} scope="col"
        className={column.format === 'text' ? 'excel-text' : 'excel-number'} dir="auto">{column.label}</th>)}</tr></thead>
      <tbody>{sheet.rows.map((row, index) => <tr key={index}>{row.map((value, position) => {
        const { format, label } = sheet.columns[position];
        return <td key={label} className={format === 'text' ? 'excel-text' : 'excel-number'} dir="auto">{displayCell(value, format)}</td>;
      })}</tr>)}</tbody>
      {summaries && <tfoot><tr>{sheet.columns.map((column, index) => <td key={column.label}
        className={column.summary === 'none' ? 'excel-text' : 'excel-number'}>{displaySummary(sheet, index)}</td>)}</tr></tfoot>}
    </table>
  </div>;
}

export function ExcelStudio({ bridge, locked, onClose }: {
  bridge: Pick<Bridge, 'exportExcelWorkbook'>; locked: boolean; onClose: () => void;
}) {
  const firstField = useRef<HTMLInputElement>(null);
  const running = useRef(false);
  const nextSheet = useRef(2);
  const [draft, setDraft] = useState<WorkbookDraft>(() => ({ title: '', theme: 'report', sheets: [blankSheet(1)] }));
  const [active, setActive] = useState(1);
  const [preview, setPreview] = useState<{ source: WorkbookDraft; workbook: WorkbookExport } | null>(null);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const exportWorkbook = bridge.exportExcelWorkbook;
  const sheet = draft.sheets.find(item => item.id === active) ?? draft.sheets[0];
  const table = useMemo(() => parseTable(sheet.source), [sheet.source]);
  const current = preview?.source === draft;
  const previewSheet = preview?.workbook.sheets[preview.source.sheets.findIndex(item => item.id === sheet.id)];
  const disabled = locked || exporting;

  useLayoutEffect(() => { firstField.current?.focus(); }, []);

  function change(patch: Partial<WorkbookDraft>) {
    setError('');
    setNotice('');
    setDraft(previous => ({ ...previous, ...patch }));
  }

  function changeSheet(patch: Partial<Omit<SheetDraft, 'id'>>) {
    change({ sheets: draft.sheets.map(item => item.id === sheet.id ? { ...item, ...patch } : item) });
  }

  function changeData(source: string) {
    if (source.length <= WORKBOOK_LIMITS.source) {
      changeSheet({ source });
      return;
    }
    setPreview(null);
    setNotice('');
    setError('This sheet exceeds 110,000 characters. Split the data before pasting again.');
  }

  function addSheet() {
    if (disabled || draft.sheets.length >= WORKBOOK_LIMITS.sheets) return;
    const names = new Set(draft.sheets.map(item => item.name.trim().toLowerCase()));
    while (names.has(`sheet ${nextSheet.current}`)) nextSheet.current++;
    const entry = blankSheet(nextSheet.current++);
    change({ sheets: [...draft.sheets, entry] });
    setActive(entry.id);
  }

  function removeSheet() {
    if (disabled || draft.sheets.length < 2) return;
    const remaining = draft.sheets.filter(item => item.id !== sheet.id);
    change({ sheets: remaining });
    setActive(remaining[0].id);
  }

  function prepare() {
    if (locked || running.current) return;
    setNotice('');
    const result = compileWorkbook(draft);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    setError('');
    setPreview({ source: draft, workbook: result.value });
  }

  async function save() {
    if (locked || running.current || !current || !preview || !exportWorkbook) return;
    running.current = true;
    setExporting(true);
    setError('');
    setNotice('Choose the destination in Windows and review the export.');
    try {
      const receipt = await exportWorkbook(preview.workbook);
      if (receipt?.saved !== true || Object.keys(receipt).length !== 1) throw new Error('excel_receipt_invalid');
      setNotice('Excel workbook saved.');
    } catch (failure) {
      const code = typeof failure === 'string' ? failure : failure instanceof Error ? failure.message : '';
      setNotice(code === 'cancelled' ? 'Export cancelled.' : '');
      if (code !== 'cancelled') {
        setError(Object.hasOwn(errors, code) ? errors[code] : 'Could not confirm the export. Check the chosen folder before trying again.');
      }
    } finally {
      running.current = false;
      setExporting(false);
    }
  }

  return <section className="excel-studio" aria-labelledby="excel-studio-heading">
    <header className="excel-studio-header">
      <div><h2 id="excel-studio-heading">{EXCEL_STUDIO_NAME}</h2><p>{EXCEL_STUDIO_DESCRIPTION}</p></div>
      <button type="button" className="secondary-action" disabled={exporting} onClick={onClose}>Close Excel Studio</button>
    </header>
    <form className="excel-editor" onSubmit={event => { event.preventDefault(); prepare(); }}>
      <fieldset disabled={disabled}>
        <div className="excel-workbook-fields">
          <div className="excel-field"><label htmlFor="excel-title">Workbook title</label>
            <input ref={firstField} id="excel-title" value={draft.title} maxLength={WORKBOOK_LIMITS.title} required
              onChange={event => change({ title: event.target.value })}/></div>
          <div className="excel-field"><label htmlFor="excel-theme">Layout</label>
            <select id="excel-theme" value={draft.theme} onChange={event => change({ theme: event.target.value === 'tracker' ? 'tracker' : 'report' })}>
              <option value="report">Report</option><option value="tracker">Tracker</option>
            </select></div>
        </div>
        <div className="excel-sheets" role="group" aria-label="Worksheets">
          {draft.sheets.map(entry => <button type="button" className="secondary-action" key={entry.id} aria-pressed={sheet.id === entry.id}
            onClick={() => setActive(entry.id)}>{entry.name.trim() || 'Unnamed sheet'}</button>)}
          <button type="button" className="secondary-action" disabled={draft.sheets.length >= WORKBOOK_LIMITS.sheets} onClick={addSheet}>Add sheet</button>
        </div>
        <div className="excel-field">
          <label htmlFor="excel-sheet-name">Sheet name</label>
          <div className="excel-sheet-name">
            <input id="excel-sheet-name" maxLength={WORKBOOK_LIMITS.sheetName} value={sheet.name} required
              onChange={event => changeSheet({ name: event.target.value })}/>
            <button type="button" className="secondary-action" disabled={draft.sheets.length < 2} onClick={removeSheet}>Remove sheet</button>
          </div>
        </div>
        <div className="excel-field"><label htmlFor="excel-data">Tab-separated data</label>
          <textarea id="excel-data" value={sheet.source} rows={7} spellCheck={false} aria-describedby="excel-data-instructions"
            onChange={event => changeData(event.target.value)}/>
          <p id="excel-data-instructions">Paste rows from a spreadsheet or add tab-separated text. Use column names in the first row.</p>
        </div>
        {table.ok && <div className="excel-column-options" role="group" aria-label="Column formats and summaries">
          {table.value.labels.map((label, index) => {
            const setting = columnSettings(sheet, label);
            const update = (format: CellFormat, summary: Summary) => changeSheet({
              settings: { ...sheet.settings, [label.toLowerCase()]: { format, summary: validSummary(format, summary) ? summary : 'none' } },
            });
            return <div className="excel-column" key={label}>
              <strong dir="auto">{label}</strong>
              <div className="excel-field"><label htmlFor={`excel-format-${index}`}>Format for {label}</label>
                <select id={`excel-format-${index}`} value={setting.format} onChange={event => {
                  const format = FORMATS.find(([value]) => value === event.target.value)?.[0] ?? 'text';
                  update(format, setting.summary);
                }}>{FORMATS.map(([value, name]) => <option key={value} value={value}>{name}</option>)}</select></div>
              <div className="excel-field"><label htmlFor={`excel-summary-${index}`}>Summary for {label}</label>
                <select id={`excel-summary-${index}`} value={setting.summary} onChange={event => {
                  const summary = SUMMARIES.find(([value]) => value === event.target.value)?.[0] ?? 'none';
                  update(setting.format, summary);
                }}>{SUMMARIES.filter(([value]) => validSummary(setting.format, value)).map(([value, name]) => <option key={value} value={value}>{name}</option>)}</select></div>
            </div>;
          })}
        </div>}
        <div className="excel-actions"><button className="primary-action" type="submit">Update preview</button>
          <button className="secondary-action" type="button" onClick={() => void save()}
            disabled={!current || !exportWorkbook}>Export .xlsx</button></div>
      </fieldset>
    </form>
    <section className="excel-preview" aria-labelledby="excel-preview-heading">
      <h3 id="excel-preview-heading">Workbook preview</h3>
      {preview && !current && <p role="status">Update the preview to export your changes.</p>}
      {!exportWorkbook && <p>Excel export requires the Aster Windows host.</p>}
      {notice && <p role="status">{notice}</p>}
      {error && <p className="inline-state" role="alert">{error}</p>}
      {preview && previewSheet
        ? <SheetPreview title={preview.workbook.title} sheet={previewSheet} theme={preview.workbook.theme}/>
        : <p>The selected worksheet will appear here after you update the preview.</p>}
    </section>
  </section>;
}
