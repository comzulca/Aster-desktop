import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { ExcelStudio } from './ExcelStudio';
import { blankSheet, compileWorkbook, parseTable } from './excel-workbook';
import type { WorkbookExport } from './excel-workbook';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;

it('opens Excel Studio only in Skills and restores focus (T-155)', async () => {
  render(<App bridge={fakeBridge().bridge}/>);
  await userEvent.click(button('Settings'));
  await userEvent.click(button('Addons'));
  await userEvent.click(button('Open Addons workspace'));
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(screen.queryByRole('button', { name: 'Open Excel Studio' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Skills' }));
  const launcher = await screen.findByRole('button', { name: 'Open Excel Studio' });
  await userEvent.click(launcher);
  expect(screen.getByRole('heading', { name: 'Excel Studio' })).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByLabelText('Workbook title'));
  await userEvent.click(button('Close Excel Studio'));
  expect(document.activeElement).toBe(launcher);
});

const fill = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

function prepare() {
  fill('Workbook title', 'Control mensual');
  fill('Sheet name', 'Registro');
  fill('Tab-separated data', 'Código\tImporte\tAvance\tFecha\n001\t120.5\t25%\t2024-02-29\n=x\t-20.50\t75\t2026-12-02');
  fill('Format for Importe', 'eur');
  fill('Summary for Importe', 'sum');
  fill('Format for Avance', 'percentage');
  fill('Summary for Avance', 'average');
  fill('Format for Fecha', 'date');
  fireEvent.click(button('Update preview'));
}

it('previews typed data, allows independent sheets and exports only a current draft (T-156/T-157)', async () => {
  const exportExcelWorkbook = vi.fn(async (_input: WorkbookExport) => ({ saved: true as const }));
  render(<ExcelStudio bridge={{ exportExcelWorkbook }} locked={false} onClose={() => {}}/>);
  expect(button('Export .xlsx').disabled).toBe(true);
  prepare();
  const preview = screen.getByRole('region', { name: 'Worksheet preview for Registro' });
  expect(within(preview).getByRole('cell', { name: '001' }).textContent).toBe('001');
  expect(within(preview).getByRole('cell', { name: '=x' })).toBeTruthy();
  expect(within(preview).getByRole('cell', { name: '€100.00' })).toBeTruthy();
  expect(within(preview).getByRole('cell', { name: '50.0%' })).toBeTruthy();
  expect(within(preview).getByRole('cell', { name: '2024-02-29' })).toBeTruthy();
  fireEvent.click(button('Add sheet'));
  expect(button('Export .xlsx').disabled).toBe(true);
  fill('Sheet name', 'Notas');
  fill('Tab-separated data', 'Nota\n"acento; dato"');
  fireEvent.click(button('Update preview'));
  expect(screen.getByRole('region', { name: 'Worksheet preview for Notas' })).toBeTruthy();
  fireEvent.click(button('Registro'));
  expect(button('Export .xlsx').disabled).toBe(false);
  fireEvent.click(button('Export .xlsx'));
  await screen.findByText('Excel workbook saved.');
  expect(exportExcelWorkbook).toHaveBeenCalledTimes(1);
  const [input] = exportExcelWorkbook.mock.calls[0];
  expect(Object.keys(input).sort()).toEqual(['sheets', 'theme', 'title', 'version']);
  expect(input.sheets[0].columns[1]).toEqual({ label: 'Importe', format: 'eur', summary: 'sum' });
  expect(input.sheets[1].rows).toEqual([['acento; dato']]);
  expect(input.sheets[0].rows[1][0]).toBe('=x');
});

it('freezes a pending export, then preserves the draft and correct controls on cancellation (T-158)', async () => {
  let cancel!: (reason: string) => void;
  const exportExcelWorkbook = vi.fn(() => new Promise<{ saved: true }>((_, reject) => { cancel = reject; }));
  const close = vi.fn();
  render(<ExcelStudio bridge={{ exportExcelWorkbook }} locked={false} onClose={close}/>);
  prepare();
  fireEvent.click(button('Export .xlsx'));
  fireEvent.click(button('Export .xlsx'));
  fireEvent.click(button('Close Excel Studio'));
  expect(button('Close Excel Studio').disabled).toBe(true);
  expect(close).not.toHaveBeenCalled();
  expect(exportExcelWorkbook).toHaveBeenCalledTimes(1);
  await act(async () => cancel('cancelled'));
  expect(await screen.findByText('Export cancelled.')).toBeTruthy();
  expect(button('Export .xlsx').disabled).toBe(false);
  expect((screen.getByLabelText('Workbook title') as HTMLInputElement).value).toBe('Control mensual');
});

it('rejects malformed tabular data and invalid values before calling the host (T-156/T-158)', () => {
  const exportExcelWorkbook = vi.fn();
  render(<ExcelStudio bridge={{ exportExcelWorkbook }} locked={false} onClose={() => {}}/>);
  prepare();
  fill('Tab-separated data', 'Name\tname\n123\tother');
  fireEvent.click(button('Update preview'));
  expect(screen.getByRole('alert').textContent).toContain('distinct name');
  fill('Tab-separated data', 'Importe\n12,7');
  fireEvent.click(button('Update preview'));
  expect(screen.getByRole('alert').textContent).toContain('input row 2');
  fireEvent.click(button('Export .xlsx'));
  expect(exportExcelWorkbook).not.toHaveBeenCalled();
});

it('reports a denied overwrite without reporting a save (T-158)', async () => {
  const exportExcelWorkbook = vi.fn().mockRejectedValue('excel_file_exists');
  render(<ExcelStudio bridge={{ exportExcelWorkbook }} locked={false} onClose={() => {}}/>);
  prepare();
  fireEvent.click(button('Export .xlsx'));
  expect((await screen.findByRole('alert')).textContent).toContain('already in use');
  expect(screen.queryByText('Excel workbook saved.')).toBeNull();
});

it('rejects an oversized paste without exporting a truncated or stale workbook (T-156/T-158)', () => {
  const exportExcelWorkbook = vi.fn();
  render(<ExcelStudio bridge={{ exportExcelWorkbook }} locked={false} onClose={() => {}}/>);
  prepare();
  const input = screen.getByLabelText('Tab-separated data') as HTMLTextAreaElement;
  const retained = input.value;
  fill('Tab-separated data', 'x'.repeat(110_001));
  expect(screen.getByRole('alert').textContent).toContain('110,000');
  expect(input.value).toBe(retained);
  expect(button('Export .xlsx').disabled).toBe(true);
  expect(exportExcelWorkbook).not.toHaveBeenCalled();
});

it('preserves quoted clipboard fields, embedded separators and trailing blank positions (T-156)', () => {
  expect(parseTable('A\tB\tC\r\n"á\tsegunda\n""cita"""\t001\r\n"b"\t\t')).toEqual({
    ok: true, value: { labels: ['A', 'B', 'C'], rows: [['á\tsegunda\n"cita"', '001', ''], ['b', '', '']] },
  });
  expect(parseTable('A\tB\n"open\t12').ok).toBe(false);
  expect(parseTable('A\tB\n"closed" stray\t12').ok).toBe(false);
  expect(parseTable('A\tB\n123\t12\textra').ok).toBe(false);
});

it('enforces Excel sheet names and date precision and supports a header-only template (T-156)', () => {
  const template = { ...blankSheet(1, 'Reporte'), source: 'Día',
    settings: { día: { format: 'date' as const, summary: 'count' as const } } };
  const draft = { title: 'Plan', theme: 'tracker' as const, sheets: [template] };
  expect(compileWorkbook(draft)).toMatchObject({ ok: true, value: { sheets: [{ rows: [] }] } });
  expect(compileWorkbook({ ...draft, sheets: [template, { ...template, id: 2, name: 'reporte' }] }).ok).toBe(false);
  expect(compileWorkbook({ ...draft, sheets: [{ ...template, name: 'History' }] }).ok).toBe(false);
  expect(compileWorkbook({ ...draft, sheets: [{ ...template, source: 'Día\n1900-02-29' }] }).ok).toBe(false);
  expect(compileWorkbook({ ...draft, sheets: [{ ...template, source: 'Día\n2000-02-29' }] }).ok).toBe(true);
});
