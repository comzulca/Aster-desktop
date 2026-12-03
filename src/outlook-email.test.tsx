import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { OutlookEmail } from './OutlookEmail';
import type { OutlookIntent, OutlookReply, OutlookStatus } from './outlook-email';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(() => { cleanup(); vi.useRealTimers(); });

const clientId = '01234567-89ab-cdef-0123-456789abcdef';
const pending: OutlookStatus = {
  state: 'awaitingSignIn', userCode: 'QA67-ASTER', verificationUri: 'https://microsoft.com/devicelogin',
  expiresIn: 900, checkIn: 0,
};
const connected: OutlookStatus = { state: 'connected', expiresIn: 3600 };
const disconnected: OutlookStatus = { state: 'disconnected' };
const metadata = { subject: 'Synthetic invoice', sender: 'Test <sender@example.test>', receivedAt: '2026-11-29T20:11:00Z' };
const content = '<img src="https://example.test/pixel">\n<a href="https://example.test">synthetic link</a>';
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement;

function fixture() {
  const { bridge } = fakeBridge(baseline);
  bridge.getCustomization = vi.fn(async () => ({ revision: 0, entries: [] }));
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = vi.fn();
  bridge.importCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  let current: OutlookStatus = disconnected;
  const status = vi.fn(async () => current);
  const action = vi.fn(async (intent: OutlookIntent): Promise<OutlookReply> => {
    switch (intent.kind) {
      case 'connect':
        current = pending;
        return { kind: 'status', status: current };
      case 'checkSignIn':
        current = connected;
        return { kind: 'status', status: current };
      case 'inbox':
        return { kind: 'messages', listId: '1', messages: [{ ...metadata, preview: 'Example preview' }], moreAvailable: true };
      case 'search':
        return { kind: 'messages', listId: '2', messages: [], moreAvailable: false };
      case 'read':
        return { kind: 'message', message: { ...metadata, body: content, truncated: true } };
      case 'disconnect':
        current = disconnected;
        return { kind: 'status', status: current };
    }
  });
  bridge.getOutlookEmailStatus = status;
  bridge.outlookEmailAction = action;
  return { bridge, status, action, setStatus: (next: OutlookStatus) => { current = next; } };
}

it('opens Outlook_Email only from Plugins without authenticating and restores navigation on close (T-127)', async () => {
  const fixtureHost = fixture();
  render(<App bridge={fixtureHost.bridge}/>);
  await userEvent.click(button('Settings'));
  await userEvent.click(button('Addons'));
  await userEvent.click(button('Open Addons workspace'));
  expect(screen.queryByRole('button', { name: 'Outlook_Email' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  const launcher = await screen.findByRole('button', { name: 'Outlook Email' });
  expect(fixtureHost.status).not.toHaveBeenCalled();
  await userEvent.click(launcher);
  expect(await screen.findByRole('heading', { name: 'Outlook_Email' })).toBeTruthy();
  await screen.findByRole('textbox', { name: 'Microsoft Entra application (client) ID' });
  expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Outlook_Email' }));
  expect(fixtureHost.status).toHaveBeenCalledOnce();
  expect(fixtureHost.action).not.toHaveBeenCalled();
  expect(button('Return to chat').disabled).toBe(true);
  expect(button('Plugin Creator').disabled).toBe(true);
  await userEvent.click(button('Close Outlook_Email'));
  expect(screen.queryByRole('heading', { name: 'Outlook_Email' })).toBeNull();
  expect(document.activeElement).toBe(launcher);
  expect(button('Return to chat').disabled).toBe(false);
  expect(button('Plugin Creator').disabled).toBe(false);
});

it('requires explicit sign-in and mailbox commands, renders text and discards the session (T-128–131)', async () => {
  const f = fixture();
  render(<OutlookEmail bridge={f.bridge} locked={false} onClose={vi.fn()}/>);
  const field = await screen.findByRole('textbox', { name: 'Microsoft Entra application (client) ID' });
  await userEvent.type(field, 'wrong');
  expect(button('Connect Outlook').disabled).toBe(true);
  fireEvent.change(field, { target: { value: clientId } });
  await userEvent.click(button('Connect Outlook'));
  expect(await screen.findByText('QA67-ASTER')).toBeTruthy();
  expect(f.action.mock.calls).toEqual([[{ kind: 'connect', clientId }]]);
  await userEvent.click(button('Check sign-in'));
  expect(await screen.findByText('Signed in to Outlook.')).toBeTruthy();
  expect(f.action.mock.calls).toEqual([[{ kind: 'connect', clientId }], [{ kind: 'checkSignIn' }]]);
  await userEvent.click(button('Load inbox'));
  expect(await screen.findByText('Example preview')).toBeTruthy();
  expect(screen.getByText(/Showing the first page/)).toBeTruthy();
  const resultButton = button(/Synthetic invoice/);
  await userEvent.click(resultButton);
  const mail = await screen.findByRole('article', { name: 'Outlook message' });
  expect(mail.querySelector('pre')?.textContent).toBe(content);
  expect(mail.querySelector('img, a')).toBeNull();
  expect(f.action).toHaveBeenLastCalledWith({ kind: 'read', listId: '1', index: 0 });
  expect(within(mail).getByText('Only the first 32,000 characters are shown.')).toBeTruthy();
  await userEvent.click(button('Back to results'));
  expect(screen.queryByRole('article')).toBeNull();
  const search = screen.getByRole('searchbox', { name: 'Search Outlook' });
  fireEvent.change(search, { target: { value: 'subject:secret' } });
  expect(button('Search mailbox').disabled).toBe(true);
  fireEvent.change(search, { target: { value: ' Q4 & invoice ' } });
  await userEvent.click(button('Search mailbox'));
  expect(await screen.findByText('No messages found.')).toBeTruthy();
  expect(f.action).toHaveBeenLastCalledWith({ kind: 'search', query: 'Q4 & invoice' });
  await userEvent.click(button('Disconnect Outlook'));
  expect(await screen.findByText('Disconnected from Outlook.')).toBeTruthy();
  expect(screen.queryByRole('searchbox', { name: 'Search Outlook' })).toBeNull();
  expect(screen.queryByText('Example preview')).toBeNull();
  expect(f.bridge.sendMessage).not.toHaveBeenCalled();
});

it('drops a late inbox result after explicit disconnection (T-130)', async () => {
  const f = fixture();
  f.setStatus(connected);
  let complete!: (reply: OutlookReply) => void;
  f.action.mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
  render(<OutlookEmail bridge={f.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Load inbox' }));
  await userEvent.click(button('Disconnect Outlook'));
  await act(async () => complete({ kind: 'messages', listId: '1', messages: [{ ...metadata, preview: 'Late private result' }], moreAvailable: false }));
  expect(screen.queryByText('Late private result')).toBeNull();
  expect(await screen.findByText('Disconnected from Outlook.')).toBeTruthy();
});

it('keeps the fixed error separate from provider text and recovers after native cancellation (T-131)', async () => {
  const f = fixture();
  f.setStatus(connected);
  f.action.mockRejectedValueOnce('cancelled');
  render(<OutlookEmail bridge={f.bridge} locked={false} onClose={vi.fn()}/>);
  const search = await screen.findByRole('searchbox', { name: 'Search Outlook' });
  fireEvent.change(search, { target: { value: 'QA only' } });
  await userEvent.click(button('Search mailbox'));
  expect((await screen.findByRole('alert')).textContent).toBe('The Windows review was cancelled.');
  expect((search as HTMLInputElement).value).toBe('QA only');
  f.action.mockRejectedValueOnce(new Error('PRIVATE-SYNTHETIC-DETAIL'));
  await userEvent.click(button('Search mailbox'));
  expect((await screen.findByRole('alert')).textContent).toBe('Outlook could not complete the request. Try again in a moment.');
  expect(screen.queryByText(/PRIVATE-SYNTHETIC-DETAIL/)).toBeNull();
});

it('does not show a verification URL outside the fixed Microsoft destinations (T-130)', async () => {
  const f = fixture();
  f.status.mockResolvedValueOnce({ ...pending, verificationUri: 'https://example.test/device' });
  render(<OutlookEmail bridge={f.bridge} locked={false} onClose={vi.fn()}/>);
  expect((await screen.findByRole('alert')).textContent).toBe('The Outlook session could not be verified.');
  expect(screen.queryByText('QA67-ASTER')).toBeNull();
  expect(f.action).not.toHaveBeenCalled();
});

it('removes an expired sign-in code without polling Microsoft (T-128)', async () => {
  const f = fixture();
  f.setStatus({ ...pending, checkIn: 2, expiresIn: 2 });
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'performance'] });
  render(<OutlookEmail bridge={f.bridge} locked={false} onClose={vi.fn()}/>);
  await act(async () => {});
  expect(button('Check sign-in').disabled).toBe(true);
  await act(async () => vi.advanceTimersByTime(2000));
  expect(screen.queryByText('QA67-ASTER')).toBeNull();
  expect(screen.getByText('The Microsoft sign-in code expired.')).toBeTruthy();
  expect(f.action).not.toHaveBeenCalled();
});
