import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { Gmail } from './GmailPanel';
import type { GmailIntent, GmailReply, GmailStatus } from './gmail';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(() => { cleanup(); vi.useRealTimers(); });

const disconnected: GmailStatus = { state: 'disconnected' };
const waiting: GmailStatus = { state: 'awaitingBrowser', expiresIn: 180 };
const connected: GmailStatus = { state: 'connected', expiresIn: 3600 };
const metadata = { subject: 'Synthetic Gmail result', sender: 'QA <qa@example.test>', receivedAt: 'Sun, 29 Nov 2026 22:31:00 +0000' };
const content = '<img src="https://example.test/pixel">\n<a href="https://example.test">Synthetic link</a>';
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement;
const inbox: GmailReply = { kind: 'messages', listId: '1', messages: [{ ...metadata, preview: 'Fixture preview' }], moreAvailable: true };

function fixture() {
  const { bridge } = fakeBridge(baseline);
  bridge.getCustomization = vi.fn(async () => ({ revision: 0, entries: [] }));
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = vi.fn();
  bridge.importCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();

  let state: GmailStatus = disconnected;
  const setStatus = (value: GmailStatus) => { state = value; };
  const load = vi.fn(async () => state);
  const action = vi.fn(async (intent: GmailIntent): Promise<GmailReply> => {
    switch (intent.kind) {
      case 'connect':
        setStatus(waiting);
        return { kind: 'status', status: state };
      case 'disconnect':
        setStatus(disconnected);
        return { kind: 'status', status: state };
      case 'inbox':
        return inbox;
      case 'search':
        return { kind: 'messages', listId: '2', messages: [], moreAvailable: false };
      case 'read':
        return { kind: 'message', message: { ...metadata, body: content, truncated: true } };
    }
  });
  bridge.getGmailStatus = load;
  bridge.gmailAction = action;
  return { bridge, load, action, setStatus };
}

it('opens Gmail only from Plugins and restores Addons navigation (T-133)', async () => {
  const host = fixture();
  render(<App bridge={host.bridge}/>);
  await userEvent.click(button('Settings'));
  await userEvent.click(button('Addons'));
  await userEvent.click(button('Open Addons workspace'));
  expect(screen.queryByRole('button', { name: 'Gmail' })).toBeNull();
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(host.load).not.toHaveBeenCalled();
  const launcher = button('Gmail');
  await userEvent.click(launcher);
  const heading = await screen.findByRole('heading', { name: 'Gmail' });
  expect(document.activeElement).toBe(heading);
  await screen.findByRole('button', { name: 'Connect Gmail' });
  expect(host.action).not.toHaveBeenCalled();
  expect(button('Add plugin').disabled).toBe(true);
  expect(button('Return to chat').disabled).toBe(true);
  await userEvent.click(button('Close Gmail'));
  expect(document.activeElement).toBe(launcher);
  expect(button('Add plugin').disabled).toBe(false);
  expect((screen.getByRole('tab', { name: 'Skills' }) as HTMLButtonElement).disabled).toBe(false);
  expect(button('Manage Blender').disabled).toBe(true);
  expect(button('Return to chat').disabled).toBe(false);
});

it('does not initiate requests until explicit sign-in and cancels a pending attempt on close (T-134)', async () => {
  const host = fixture();
  const onClose = vi.fn();
  render(<Gmail bridge={host.bridge} locked={false} onClose={onClose}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Connect Gmail' }));
  expect(await screen.findByText('Finish signing in to Google in your system browser.')).toBeTruthy();
  expect(host.action.mock.calls).toEqual([[{ kind: 'connect' }]]);
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(screen.queryByRole('link')).toBeNull();
  await userEvent.click(button('Close Gmail'));
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'disconnect' });
  expect(onClose).toHaveBeenCalledOnce();
});

it('observes browser completion locally and waits for a user action before reading mail (T-134)', async () => {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
  const host = fixture();
  render(<Gmail bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await act(async () => {});
  fireEvent.click(button('Connect Gmail'));
  await act(async () => {});
  host.setStatus(connected);
  await act(async () => vi.advanceTimersByTime(1000));
  expect(screen.getByText('Signed in to Gmail.')).toBeTruthy();
  expect(host.action.mock.calls).toEqual([[{ kind: 'connect' }]]);
  expect(button('Load inbox').disabled).toBe(false);
});

it('loads mailbox metadata, opens literal text and sends one exact Gmail query (T-135/T-137)', async () => {
  const host = fixture();
  host.setStatus(connected);
  render(<Gmail bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Load inbox' }));
  expect(await screen.findByText(/Showing the first page/)).toBeTruthy();
  await userEvent.click(button(/Synthetic Gmail result/));
  const mail = await screen.findByRole('article', { name: 'Gmail message' });
  expect(mail.querySelector('pre')?.textContent).toBe(content);
  expect(mail.querySelector('img, a')).toBeNull();
  expect(within(mail).getByText('Only the first 32,000 characters are shown.')).toBeTruthy();
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'read', listId: '1', index: 0 });
  await userEvent.click(button('Back to results'));
  const search = screen.getByRole('searchbox', { name: 'Search Gmail' });
  fireEvent.change(search, { target: { value: 'X\u202ey' } });
  expect(button('Search mailbox').disabled).toBe(true);
  const query = 'from:qa@example.test subject:"Q4 & figures"';
  fireEvent.change(search, { target: { value: ' ' + query + ' ' } });
  await userEvent.click(button('Search mailbox'));
  expect(await screen.findByText('No messages found.')).toBeTruthy();
  expect(host.action).toHaveBeenLastCalledWith({ kind: 'search', query });
  await userEvent.click(button('Disconnect Gmail'));
  expect(await screen.findByText('Disconnected from Gmail.')).toBeTruthy();
  expect(screen.queryByRole('searchbox', { name: 'Search Gmail' })).toBeNull();
  expect(host.bridge.sendMessage).not.toHaveBeenCalled();
});

it('discards a delayed mailbox reply after disconnection (T-136)', async () => {
  const host = fixture();
  host.setStatus(connected);
  let finish!: (reply: GmailReply) => void;
  host.action.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  render(<Gmail bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Load inbox' }));
  await userEvent.click(button('Disconnect Gmail'));
  await act(async () => finish(inbox));
  expect(await screen.findByText('Disconnected from Gmail.')).toBeTruthy();
  expect(screen.queryByText('Fixture preview')).toBeNull();
});

it('keeps search input after review cancellation and bounds errors (T-137)', async () => {
  const host = fixture();
  host.setStatus(connected);
  host.action.mockRejectedValueOnce('cancelled').mockRejectedValueOnce('synthetic private OAuth value');
  render(<Gmail bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  const search = await screen.findByRole('searchbox', { name: 'Search Gmail' }) as HTMLInputElement;
  fireEvent.change(search, { target: { value: 'is:unread' } });
  await userEvent.click(button('Search mailbox'));
  expect((await screen.findByRole('alert')).textContent).toBe('The Windows operation was cancelled.');
  expect(search.value).toBe('is:unread');
  await userEvent.click(button('Search mailbox'));
  expect((await screen.findByRole('alert')).textContent).toBe('Gmail could not complete the request. Try again in a moment.');
  expect(screen.queryByText('synthetic private OAuth value')).toBeNull();
});

it('expires pending sign-in and offers a fresh attempt without another OAuth command (T-136)', async () => {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
  const host = fixture();
  host.setStatus(waiting);
  render(<Gmail bridge={host.bridge} locked={false} onClose={vi.fn()}/>);
  await act(async () => {});
  expect(screen.getByText('Finish signing in to Google in your system browser.')).toBeTruthy();
  host.setStatus({ state: 'signInFailed', reason: 'gmail_sign_in_expired' });
  await act(async () => vi.advanceTimersByTime(1000));
  expect(screen.queryByText('Finish signing in to Google in your system browser.')).toBeNull();
  expect(screen.getByRole('alert').textContent).toBe('The sign-in expired. Connect again to start a new attempt.');
  expect(button('Connect Gmail').disabled).toBe(false);
  expect(host.action).not.toHaveBeenCalled();
});
