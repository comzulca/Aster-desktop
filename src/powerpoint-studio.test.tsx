import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { PowerPointStudio } from './PowerPointStudio';
import { blankSlide, compileDeck } from './powerpoint-deck';
import type { DeckExport } from './powerpoint-deck';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;

it('opens PowerPoint Studio from Skills and returns focus on close (T-160)', async () => {
  render(<App bridge={fakeBridge().bridge}/>);
  await userEvent.click(button('Settings'));
  await userEvent.click(button('Addons'));
  await userEvent.click(button('Open Addons workspace'));
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(screen.queryByRole('button', { name: 'Open PowerPoint Studio' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Skills' }));
  const launcher = await screen.findByRole('button', { name: 'Open PowerPoint Studio' });
  await userEvent.click(launcher);
  expect(screen.getByRole('heading', { name: 'PowerPoint Studio' })).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByLabelText('Presentation title'));
  await userEvent.click(button('Close PowerPoint Studio'));
  expect(document.activeElement).toBe(launcher);
});

const fill = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGMUzy//z8DAwAAAC5gB/mhrexAAAAAASUVORK5CYII=';
const preview = () => screen.getByRole('article', { name: 'Slide preview' });

function prepare() {
  fill('Presentation title', 'Control operativo');
  fill('Subtitle (optional)', 'Informe mensual');
  fireEvent.click(button('Update preview'));
}

it('previews native layout semantics, reorders slides and exports only the current draft (T-161/T-162)', async () => {
  const exportPowerPoint = vi.fn(async (_input: DeckExport) => ({ saved: true as const }));
  render(<PowerPointStudio bridge={{ exportPowerPoint }} locked={false} onClose={() => {}}/>);
  expect(button('Export .pptx').disabled).toBe(true);
  prepare();
  expect(within(preview()).getByRole('heading', { name: 'Control operativo' })).toBeTruthy();
  fireEvent.click(button('Add slide'));
  fill('Slide layout', 'table');
  fill('Slide title', 'Matriz');
  fill('Tab-separated table', 'Acción\tEstado\nRevisar\tActivo');
  fireEvent.click(button('Add slide'));
  fill('Slide layout', 'chart');
  fill('Slide title', 'Resultados');
  fill('Series name', 'Valores');
  fill('Chart data', 'Inicial\t32\nFinal\t44.25');
  fireEvent.click(button('Move slide earlier'));
  expect(button('Export .pptx').disabled).toBe(true);
  fireEvent.click(button('Update preview'));
  expect(within(preview()).getByRole('progressbar', { name: 'Final' }).getAttribute('value')).toBe('44.25');
  fireEvent.click(button('Slide 3'));
  expect(within(preview()).getByRole('columnheader', { name: 'Estado' })).toBeTruthy();
  fireEvent.click(button('Export .pptx'));
  await screen.findByText('PowerPoint presentation saved.');
  expect(exportPowerPoint).toHaveBeenCalledTimes(1);
  const input = exportPowerPoint.mock.calls[0][0];
  expect(Object.keys(input).sort()).toEqual(['slides', 'theme', 'title', 'version']);
  expect(input.slides.map(slide => slide.layout)).toEqual(['cover', 'chart', 'table']);
});

it('uses the host-selected PNG and coerces neither picture links nor text (T-161/T-163)', async () => {
  const choosePowerPointPicture = vi.fn()
    .mockResolvedValueOnce({ png: 'https://example.test/other.png', width: 2, height: 1 })
    .mockResolvedValueOnce({ png, width: 2, height: 1 });
  render(<PowerPointStudio bridge={{ choosePowerPointPicture }} locked={false} onClose={() => {}}/>);
  prepare();
  fireEvent.click(button('Add slide'));
  fill('Slide layout', 'picture');
  fill('Slide title', 'Proceso');
  fill('Picture description', 'Flujo de control');
  fill('Caption (optional)', '<img src="https://example.test/pixel">');
  fireEvent.click(button('Choose picture'));
  await screen.findByRole('alert');
  fireEvent.click(button('Choose picture'));
  await screen.findByText('Picture selected.');
  fireEvent.click(button('Update preview'));
  expect(within(preview()).getAllByRole('img')).toHaveLength(1);
  expect(within(preview()).getByRole('img', { name: 'Flujo de control' }).getAttribute('src')).toBe('data:image/png;base64,' + png);
  expect(preview().textContent).toContain('<img src="https://example.test/pixel">');
});

it('excludes concurrent exports and retains content after a cancelled native review (T-163)', async () => {
  let cancel!: (reason: string) => void;
  const exportPowerPoint = vi.fn(() => new Promise<{ saved: true }>((_, reject) => { cancel = reject; }));
  const close = vi.fn();
  render(<PowerPointStudio bridge={{ exportPowerPoint }} locked={false} onClose={close}/>);
  prepare();
  fireEvent.click(button('Export .pptx'));
  fireEvent.click(button('Export .pptx'));
  fireEvent.click(button('Close PowerPoint Studio'));
  expect(button('Close PowerPoint Studio').disabled).toBe(true);
  expect(exportPowerPoint).toHaveBeenCalledTimes(1);
  expect(close).not.toHaveBeenCalled();
  await act(async () => cancel('cancelled'));
  expect(await screen.findByText('Export cancelled.')).toBeTruthy();
  expect((screen.getByLabelText('Presentation title') as HTMLInputElement).value).toBe('Control operativo');
});

it('rejects excess paste without exporting the previous snapshot (T-161/T-163)', () => {
  const exportPowerPoint = vi.fn();
  render(<PowerPointStudio bridge={{ exportPowerPoint }} locked={false} onClose={() => {}}/>);
  prepare();
  fireEvent.click(button('Add slide'));
  fill('Slide title', 'Notas');
  fill('Bullet points', 'Punto inicial');
  fireEvent.click(button('Update preview'));
  fill('Bullet points', 'x'.repeat(1301));
  expect(screen.getByRole('alert').textContent).toContain('1,300');
  expect(button('Export .pptx').disabled).toBe(true);
  expect(exportPowerPoint).not.toHaveBeenCalled();
});

it('enforces table and numeric domains and requires an accessible picture description (T-161)', () => {
  const slide = { ...blankSlide(1), title: 'Ejemplo' };
  const book = { title: 'Prueba', theme: 'editorial' as const, slides: [slide] };
  expect(compileDeck({ ...book, slides: [{ ...slide, layout: 'table', body: 'A\tB\nonly one\t\textra' }] }).ok).toBe(false);
  expect(compileDeck({ ...book, slides: [{ ...slide, layout: 'chart', body: 'Nivel\t-12' }] }).ok).toBe(false);
  expect(compileDeck({ ...book, slides: [{ ...slide, layout: 'chart', body: 'Nivel\t0.25' }] }).ok).toBe(true);
  expect(compileDeck({ ...book, slides: [{ ...slide, layout: 'picture', picture: { png, width: 2, height: 1 } }] }).ok).toBe(false);
});
