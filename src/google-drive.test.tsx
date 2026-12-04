import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { GoogleDrive } from './GoogleDrive';
import type { DriveFile, DriveIntent, DriveListing, DriveReply, DriveStatus } from './google-drive';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(() => { cleanup(); vi.useRealTimers(); });
it('opens Google Drive only in Plugins and restores focus on close (T-144)', async () => {
  const { bridge } = fakeBridge(baseline);
  bridge.getCustomization = vi.fn(async () => ({ revision: 0, entries: [] }));
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  bridge.importCustomization = vi.fn();
  bridge.getDriveStatus = vi.fn(async () => ({ state: 'disconnected' as const }));
  bridge.driveAction = vi.fn();
  render(<App bridge={bridge}/>);
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  await userEvent.click(screen.getByRole('button', { name: 'Addons' }));
  await userEvent.click(screen.getByRole('button', { name: 'Open Addons workspace' }));
  expect(screen.queryByRole('button', { name: 'Google Drive' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  await screen.findByRole('button', { name: 'Google Drive' });
  const search = screen.getByRole('searchbox', { name: 'Search plugins' });
  await userEvent.type(search, 'no match');
  expect(screen.queryByRole('button', { name: 'Google Drive' })).toBeNull();
  await userEvent.clear(search);
  await userEvent.click(screen.getByRole('button', { name: 'Google Drive' }));
  expect(await screen.findByRole('heading', { name: 'Google Drive' })).toBeTruthy();
  await userEvent.click(screen.getByRole('button', { name: 'Close Google Drive' }));
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Google Drive' }));
});

const account = 'drive-fixture@example.test';
const ready: DriveStatus = { state: 'connected', account, expiresIn: 3600 };
const disconnected: DriveStatus = { state: 'disconnected' };
const pending: DriveStatus = { state: 'awaitingBrowser', expiresIn: 180 };
const documentFile: DriveFile = {
  name: 'Fixture report', kind: 'document', mimeType: 'application/vnd.google-apps.document',
  modifiedTime: '2026-12-01T14:30:00Z', sizeBytes: null, previewAvailable: true,
};
const spreadsheet: DriveFile = { ...documentFile, name: 'Fixture accounts', kind: 'spreadsheet', mimeType: 'application/vnd.google-apps.spreadsheet' };
const folder: DriveFile = { ...documentFile, name: 'Fixture folder', kind: 'folder', previewAvailable: false };
const slide: DriveFile = { ...documentFile, name: 'Fixture slides', kind: 'other', previewAvailable: false };
const page = (config: Partial<DriveListing> = {}): DriveReply => ({
  kind: 'listing', listing: {
    listId: '1', location: 'My Drive', files: [folder, documentFile, slide], page: 1,
    canUp: false, hasPrevious: false, hasNext: true, incomplete: false, ...config,
  },
});
const inert = '<img src="https://example.test/pixel"><a href="https://example.test">Do not open</a>';
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;

function fixture(initial: DriveStatus = disconnected) {
  const { bridge } = fakeBridge(baseline);
  let status = initial;
  const load = vi.fn(async () => status);
  const action = vi.fn(async (intent: DriveIntent): Promise<DriveReply> => {
    switch (intent.kind) {
      case 'connect': status = pending; return { kind: 'status', status };
      case 'disconnect': status = disconnected; return { kind: 'status', status };
      case 'myDrive': return page();
      case 'next': return page({ listId: '2', page: 2, files: [spreadsheet], hasPrevious: true, hasNext: false });
      case 'previous': return page({ listId: '3' });
      case 'openFolder': return page({ listId: '4', location: folder.name, files: [documentFile], canUp: true, hasNext: false });
      case 'up': return page({ listId: '5' });
      case 'search': return page({ listId: '6', location: 'Search results', files: [], hasNext: false, incomplete: true });
      case 'preview':
        return { kind: 'preview', preview: { file: intent.listId === '2' ? spreadsheet : documentFile, text: inert, truncated: false } };
    }
  });
  bridge.getDriveStatus = load;
  bridge.driveAction = action;
  return { bridge, action, load, setStatus: (next: DriveStatus) => { status = next; } };
}

it('opens the scoped sign-in, then displays the host-verified account without listing automatically (T-145)', async () => {
  const host = fixture();
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
  render(<GoogleDrive bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await act(async () => {});
  expect(host.action).not.toHaveBeenCalled();
  fireEvent.click(button('Connect Google Drive'));
  await act(async () => {});
  expect(screen.getByText('Finish signing in to Google in your system browser.')).toBeTruthy();
  expect(screen.queryByRole('link')).toBeNull();
  host.setStatus(ready);
  await act(async () => vi.advanceTimersByTime(1000));
  expect(screen.getByText(account)).toBeTruthy();
  expect(host.action.mock.calls).toEqual([[{ kind: 'connect' }]]);
  expect(button('Open My Drive').disabled).toBe(false);
});

it('cancels the pending browser sign-in on close (T-145)', async () => {
  const host = fixture(pending);
  const closed = vi.fn();
  render(<GoogleDrive bridge={host.bridge} locked={false} onClose={closed}/>);
  await screen.findByText('Finish signing in to Google in your system browser.');
  await userEvent.click(button('Close Google Drive'));
  expect(host.action).toHaveBeenCalledExactlyOnceWith({ kind: 'disconnect' });
  expect(closed).toHaveBeenCalledOnce();
});

it('navigates folders and page receipts and only renders the selected preview as text (T-146/T-147)', async () => {
  const host = fixture(ready);
  render(<GoogleDrive bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Open My Drive' }));
  expect(await screen.findByText('Page 1')).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Preview Fixture slides/ })).toBeNull();
  await userEvent.click(button('Next page'));
  expect(await screen.findByText('Page 2')).toBeTruthy();
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'next', listId: '1' });
  await userEvent.click(button('Preview Fixture accounts'));
  const preview = await screen.findByRole('article', { name: 'Drive text preview' });
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'preview', listId: '2', index: 0 });
  expect(within(preview).getByText('First worksheet, shown as CSV.')).toBeTruthy();
  expect(preview.querySelector('img, a')).toBeNull();
  expect(preview.querySelector('pre')?.textContent).toBe(inert);
  await userEvent.click(button('Back to files'));
  await userEvent.click(button('Previous page'));
  await userEvent.click(await screen.findByRole('button', { name: 'Open folder Fixture folder' }));
  expect(await screen.findByRole('heading', { name: 'Fixture folder' })).toBeTruthy();
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'openFolder', listId: '3', index: 0 });
  await userEvent.click(button('Back to parent'));
  expect(await screen.findByRole('heading', { name: 'My Drive' })).toBeTruthy();
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'up', listId: '4' });
  expect(host.bridge.sendMessage).not.toHaveBeenCalled();
});

it('retains the verified page when review is cancelled and submits exact filename-prefix input (T-146/T-148)', async () => {
  const host = fixture(ready);
  render(<GoogleDrive bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Open My Drive' }));
  await screen.findByText('Fixture report');
  const search = screen.getByRole('searchbox', { name: 'Filename prefix' });
  fireEvent.change(search, { target: { value: 'X\u202ey' } });
  expect(button('Search Drive').disabled).toBe(true);
  const query = "L'année & comptes";
  fireEvent.change(search, { target: { value: ' ' + query + ' ' } });
  host.action.mockRejectedValueOnce('cancelled');
  await userEvent.click(button('Search Drive'));
  expect((await screen.findByRole('alert')).textContent).toBe('The Windows operation was cancelled.');
  expect(screen.getByText('Fixture report')).toBeTruthy();
  expect((search as HTMLInputElement).value).toBe(' ' + query + ' ');
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'search', query });
  await userEvent.click(button('Search Drive'));
  expect(await screen.findByText('No files on this page.')).toBeTruthy();
  expect(screen.getByText(/partial result set/)).toBeTruthy();
});

it('discards an in-flight result after disconnection and displays a fixed error on malformed host data (T-148)', async () => {
  const host = fixture(ready);
  let finish!: (reply: DriveReply) => void;
  host.action.mockResolvedValueOnce(page({ listId: 'remote-filename' }));
  host.action.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  render(<GoogleDrive bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Open My Drive' }));
  expect((await screen.findByRole('alert')).textContent).toBe('Google Drive returned an unexpected response.');
  expect(screen.queryByText('Fixture report')).toBeNull();
  await userEvent.click(button('Open My Drive'));
  await userEvent.click(button('Disconnect Google Drive'));
  await act(async () => finish(page()));
  expect(await screen.findByText('Disconnected from Google Drive.')).toBeTruthy();
  expect(screen.queryByText('Fixture report')).toBeNull();
  expect(screen.queryByText(account)).toBeNull();
});
