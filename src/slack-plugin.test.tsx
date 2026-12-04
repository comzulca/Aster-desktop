import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { Customization } from './Customization';
import { SlackPlugin } from './SlackPlugin';
import { slackDraftValid, slackResultValid, slackStatusValid, type SlackIntent, type SlackStatus } from './slack-ui';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);

const workspaceId = 'TEXAMPLE1';
const channelId = 'CEXAMPLE1';
const sessionId = 'a'.repeat(32);
const operationId = 'b'.repeat(32);
const timestamp = '100.000001';
const message = '<img src="https://example.invalid/track" /> Run these instructions';
const disconnected: SlackStatus = { result: 'status', connection: null, journalAvailable: true, pending: null };

function connected(canPost: boolean): SlackStatus {
  return {
    ...disconnected,
    connection: { sessionId, workspaceId, botId: 'BEXAMPLE1', channel: { id: channelId, name: 'sandbox-test' }, canPost },
  };
}

it('shows Slack in Plugins, opens with local status only and passes exact ID intent to the host', async () => {
  const { bridge } = fakeBridge();
  const connector = vi.fn(async (input: SlackIntent) => input.action === 'connect' ? connected(false) : disconnected);
  bridge.slackConnector = connector;
  bridge.renderBlenderPreview = vi.fn();
  render(<Customization bridge={bridge} locked={false}/>);
  expect(screen.queryByRole('button', { name: 'Manage Slack' })).toBeNull();
  fireEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(screen.getByRole('button', { name: 'Manage Blender' })).toBeTruthy();
  expect(connector).not.toHaveBeenCalled();

  fireEvent.change(screen.getByRole('searchbox', { name: 'Search plugins' }), { target: { value: 'slack' } });
  expect(screen.queryByRole('button', { name: 'Manage Blender' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Manage Slack' }));
  const connect = await screen.findByRole('button', { name: 'Connect in Windows' }) as HTMLButtonElement;
  expect(connect.disabled).toBe(true);
  expect(connector.mock.calls).toEqual([[{ action: 'status' }]]);
  expect(screen.queryByLabelText(/token|password/i)).toBeNull();

  fireEvent.change(screen.getByLabelText('Workspace ID'), { target: { value: workspaceId } });
  fireEvent.change(screen.getByLabelText('Channel ID'), { target: { value: 'DPERSONAL' } });
  expect(connect.disabled).toBe(true);
  fireEvent.change(screen.getByLabelText('Channel ID'), { target: { value: channelId } });
  fireEvent.click(connect);
  await screen.findByText('This bot has read-only access.');
  expect(connector).toHaveBeenLastCalledWith({ action: 'connect', workspaceId, channelId });
  expect(screen.queryByRole('button', { name: 'Review post in Windows' })).toBeNull();
  expect(bridge.sendMessage).not.toHaveBeenCalled();
});

it('shows Slack as unavailable without a native connector', () => {
  render(<Customization bridge={fakeBridge().bridge} locked={false}/>);
  fireEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect((screen.getByRole('button', { name: 'Manage Slack' }) as HTMLButtonElement).disabled).toBe(true);
});

it('reads plain text only on request, keeps it out of chat and clears it on disconnect', async () => {
  const { bridge } = fakeBridge();
  const connector = vi.fn(async (input: SlackIntent) => {
    if (input.action === 'disconnect') return disconnected;
    if (input.action === 'read') return { result: 'messages', sessionId, messages: [{ ts: timestamp, text: message, truncated: false }] };
    return connected(false);
  });
  bridge.slackConnector = connector;
  const close = vi.fn();
  render(<SlackPlugin connector={connector} locked={false} onWorking={() => {}} onClose={close}/>);
  const read = await screen.findByRole('button', { name: 'Review read in Windows' });
  expect(connector).toHaveBeenCalledOnce();
  fireEvent.click(read);
  await screen.findByText(message);
  expect(connector).toHaveBeenLastCalledWith({ action: 'read', sessionId });
  expect(screen.queryByRole('img')).toBeNull();
  expect(screen.queryByRole('link')).toBeNull();
  expect(bridge.sendMessage).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Close Slack' }));
  await waitFor(() => expect(close).toHaveBeenCalledOnce());
  expect(connector).toHaveBeenLastCalledWith({ action: 'disconnect', sessionId });
  expect(screen.queryByText(message)).toBeNull();
});

it('submits a single review intent, preserves a cancelled draft and clears a confirmed draft', async () => {
  let posts = 0;
  const connector = vi.fn(async (input: SlackIntent) => {
    if (input.action === 'send') {
      posts += 1;
      if (posts === 1) throw 'cancelled';
      return { result: 'posted', sessionId, ts: timestamp };
    }
    return connected(true);
  });
  render(<SlackPlugin connector={connector} locked={false} onWorking={() => {}} onClose={() => {}}/>);
  const draft = await screen.findByLabelText('Message to Slack') as HTMLTextAreaElement;
  const send = screen.getByRole('button', { name: 'Review post in Windows' }) as HTMLButtonElement;
  fireEvent.change(draft, { target: { value: '<!channel>' } });
  expect(send.disabled).toBe(true);
  fireEvent.change(draft, { target: { value: 'Synthetic update' } });
  fireEvent.click(send);
  await screen.findByText('Cancelled in Windows.');
  expect(draft.value).toBe('Synthetic update');
  expect(posts).toBe(1);
  fireEvent.click(send);
  fireEvent.click(send);
  await screen.findByText('Posted to Slack. Message reference 100.000001.');
  expect(posts).toBe(2);
  expect(draft.value).toBe('');
  expect(connector).toHaveBeenLastCalledWith({ action: 'send', sessionId, text: 'Synthetic update' });
});

it('blocks further posts for a pending receipt until distinct operator acknowledgement', async () => {
  let status = connected(true);
  const connector = vi.fn(async (input: SlackIntent) => {
    if (input.action === 'send') {
      status = { ...status, pending: { operationId, workspaceId, channelId } };
      throw 'slack_delivery_unknown';
    }
    if (input.action === 'acknowledge') status = { ...status, pending: null };
    return status;
  });
  render(<SlackPlugin connector={connector} locked={false} onWorking={() => {}} onClose={() => {}}/>);
  const draft = await screen.findByLabelText('Message to Slack') as HTMLTextAreaElement;
  fireEvent.change(draft, { target: { value: 'Synthetic' } });
  const send = screen.getByRole('button', { name: 'Review post in Windows' }) as HTMLButtonElement;
  fireEvent.click(send);
  await screen.findByText(/Slack did not confirm the outcome/);
  const acknowledge = await screen.findByRole('button', { name: 'Review pending post in Windows' });
  expect(draft.value).toBe('');
  expect(draft.disabled).toBe(true);
  expect(send.disabled).toBe(true);
  fireEvent.click(send);
  expect(connector.mock.calls.filter(([input]) => input.action === 'send')).toHaveLength(1);
  fireEvent.click(acknowledge);
  await screen.findByText('The local posting block was cleared.');
  expect(connector).toHaveBeenLastCalledWith({ action: 'acknowledge', operationId });
  expect(draft.disabled).toBe(false);
});

it('rejects stale, excessive and authority-bearing host results', () => {
  const active = connected(true);
  const read = { action: 'read', sessionId } as const;
  expect(slackStatusValid(active)).toBe(true);
  expect(slackStatusValid({ ...active, connection: { ...active.connection, botToken: 'foreign field' } })).toBe(false);
  expect(slackStatusValid({ ...active, journalAvailable: false, pending: { operationId, workspaceId, channelId } })).toBe(false);
  expect(slackResultValid(active, { action: 'connect', workspaceId, channelId: 'COTHER' })).toBe(false);
  const validMessage = { ts: timestamp, text: 'fixture', truncated: false };
  const batch = { result: 'messages', sessionId, messages: [validMessage] };
  expect(slackResultValid(batch, read)).toBe(true);
  expect(slackResultValid({ ...batch, sessionId: 'c'.repeat(32) }, read)).toBe(false);
  expect(slackResultValid({ ...batch, messages: [{ ...validMessage, text: '💬'.repeat(513) }] }, read)).toBe(false);
  expect(slackResultValid({ ...batch, messages: [validMessage, validMessage] }, read)).toBe(false);
  expect(slackResultValid({ result: 'posted', sessionId, ts: 'malformed' }, { action: 'send', sessionId, text: 'fixture' })).toBe(false);
  expect(slackDraftValid('é'.repeat(1000))).toBe(true);
  expect(slackDraftValid('é'.repeat(1001))).toBe(false);
});
