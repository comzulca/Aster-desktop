import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { fakeBridge } from './test-fixtures';
import { WordStudio } from './WordStudio';
import { layoutWord, wordExport } from './word-document';
import type { WordExport } from './word-document';

afterEach(cleanup);

it('opens Word Studio from Skills and restores focus on close (T-150)', async () => {
  render(<App bridge={fakeBridge().bridge}/>);
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  await userEvent.click(screen.getByRole('button', { name: 'Addons' }));
  await userEvent.click(screen.getByRole('button', { name: 'Open Addons workspace' }));
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(screen.queryByRole('button', { name: 'Open Word Studio' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Skills' }));
  await screen.findByRole('button', { name: 'Open Word Studio' });
  const search = screen.getByRole('searchbox', { name: 'Search skills' });
  fireEvent.change(search, { target: { value: 'no skill matches' } });
  expect(screen.queryByRole('button', { name: 'Open Word Studio' })).toBeNull();
  fireEvent.change(search, { target: { value: 'docx' } });
  expect(screen.getByRole('button', { name: 'Open Word Studio' })).toBeTruthy();
  await userEvent.click(button('Open Word Studio'));
  expect(screen.getByRole('heading', { name: 'Word Studio' })).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByLabelText('Document title'));
  await userEvent.click(screen.getByRole('button', { name: 'Close Word Studio' }));
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Open Word Studio' }));
});

const content = '## Resumen\n\nRevisión de **Calidad** & <img src="https://example.test/pixel">.\n\n4. Comprobar\n5. Revisar\n\n| Serie | Total |\n| --- | ---: |\n| Serie A | 42 |';
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const fill = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

function prepare() {
  fill('Document title', 'Informe editable');
  fill('Subtitle (optional)', 'Control documental');
  fill('Author (optional)', 'Equipo QA');
  fill('Paper size', 'letter');
  fill('Layout', 'brief');
  fill('Document content', content);
  fireEvent.click(button('Update preview'));
}

it('reviews aligned editable structure and sends only the current draft (T-151/T-152)', async () => {
  const exportWordDocument = vi.fn(async (_input: WordExport) => ({ saved: true as const }));
  render(<WordStudio bridge={{ exportWordDocument }} locked={false} onClose={() => {}}/>);
  expect(button('Export .docx').disabled).toBe(true);
  prepare();
  const article = screen.getByRole('article', { name: 'Word document preview' });
  expect(article.className).toBe('word-paper letter brief');
  expect(within(article).getByRole('heading', { name: 'Resumen' })).toBeTruthy();
  expect(within(article).getByRole('list').getAttribute('start')).toBe('4');
  expect(within(article).getByRole('cell', { name: '42' }).className).toBe('align-right');
  expect(article.querySelector('img')).toBeNull();
  expect(article.textContent).toContain('<img src="https://example.test/pixel">');
  expect(exportWordDocument).not.toHaveBeenCalled();
  fill('Document title', 'Revisión final');
  expect(button('Export .docx').disabled).toBe(true);
  fireEvent.click(button('Update preview'));
  fireEvent.click(button('Export .docx'));
  await screen.findByText('Word document saved.');
  expect(exportWordDocument).toHaveBeenCalledTimes(1);
  const input = exportWordDocument.mock.calls[0][0];
  expect(Object.keys(input).sort()).toEqual(['author', 'blocks', 'paper', 'subtitle', 'theme', 'title', 'version']);
  expect(input).toMatchObject({ version: 1, title: 'Revisión final', paper: 'letter', theme: 'brief' });
  expect(input.blocks.map(block => block.kind)).toEqual(['heading', 'paragraph', 'list', 'table']);
  expect(JSON.stringify(input)).toContain('"kind":"bold","text":"Calidad"');
});

it('an in-flight save freezes the editor, then cancellation retains a usable draft (T-153)', async () => {
  let cancel!: (reason: string) => void;
  const onClose = vi.fn();
  const exportWordDocument = vi.fn(() => new Promise<{ saved: true }>((_, reject) => { cancel = reject; }));
  render(<WordStudio bridge={{ exportWordDocument }} locked={false} onClose={onClose}/>);
  prepare();
  fireEvent.click(button('Export .docx'));
  fireEvent.click(button('Export .docx'));
  fireEvent.click(button('Close Word Studio'));
  expect(button('Close Word Studio').disabled).toBe(true);
  expect(screen.getByLabelText('Document content').closest('fieldset')?.disabled).toBe(true);
  expect(onClose).not.toHaveBeenCalled();
  expect(exportWordDocument).toHaveBeenCalledTimes(1);
  await act(async () => cancel('cancelled'));
  expect(await screen.findByText('Export cancelled.')).toBeTruthy();
  expect(button('Export .docx').disabled).toBe(false);
  expect((screen.getByLabelText('Document content') as HTMLTextAreaElement).value).toBe(content);
});

it('missing native export or invalid tables leave authoring available without writes (T-151/T-153)', () => {
  render(<WordStudio bridge={{}} locked={false} onClose={() => {}}/>);
  prepare();
  expect(button('Export .docx').disabled).toBe(true);
  expect(screen.getByText('Word export requires the Aster Windows host.')).toBeTruthy();
  fill('Document content', '| A | B |\n| --- | --- |\n| only one |');
  fireEvent.click(button('Update preview'));
  expect(screen.getByRole('alert').textContent).toContain('same number');
  expect(button('Export .docx').disabled).toBe(true);
});

it('reports an existing-file conflict or an invalid receipt without claiming a save (T-153)', async () => {
  const exportWordDocument = vi.fn()
    .mockRejectedValueOnce('word_file_exists')
    .mockResolvedValueOnce({ saved: false });
  render(<WordStudio bridge={{ exportWordDocument }} locked={false} onClose={() => {}}/>);
  prepare();
  fireEvent.click(button('Export .docx'));
  expect((await screen.findByRole('alert')).textContent).toContain('already in use');
  fireEvent.click(button('Export .docx'));
  expect((await screen.findByRole('alert')).textContent).toContain('Could not confirm');
  expect(screen.queryByText('Word document saved.')).toBeNull();
  expect(exportWordDocument).toHaveBeenCalledTimes(2);
});

it('keeps supplementary Unicode and refuses unsupported XML characters (T-151/T-153)', () => {
  const draft = { title: 'Calidad 🚀', subtitle: '', author: '', paper: 'a4', theme: 'report', body: 'Revisión' } as const;
  const valid = layoutWord(draft);
  expect(valid.ok && wordExport(valid.document).title).toBe('Calidad 🚀');
  for (const body of ['broken\ud800', 'broken\ufffe', 'broken\u0000']) {
    expect(layoutWord({ ...draft, body }).ok).toBe(false);
  }
});
