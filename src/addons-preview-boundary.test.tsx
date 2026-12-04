import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { Gmail } from './GmailPanel';
import { GoogleDrive } from './GoogleDrive';
import { OutlookEmail } from './OutlookEmail';
import { SlackPlugin } from './SlackPlugin';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);

const unavailable = () => Promise.reject('connector_preview_disabled');

it('leaves Gmail, Outlook and Drive disconnected when the host disables preview; performs no actions', async () => {
  const gmailAction = vi.fn();
  const outlookEmailAction = vi.fn();
  const driveAction = vi.fn();
  render(<Gmail bridge={{ ...fakeBridge().bridge, getGmailStatus: unavailable, gmailAction }} locked={false} onClose={() => {}}/>);
  render(<OutlookEmail bridge={{ ...fakeBridge().bridge, getOutlookEmailStatus: unavailable, outlookEmailAction }} locked={false} onClose={() => {}}/>);
  render(<GoogleDrive bridge={{ ...fakeBridge().bridge, getDriveStatus: unavailable, driveAction }} locked={false} onClose={() => {}}/>);
  await waitFor(() => expect(screen.getAllByText('This connector is disabled in the default build.')).toHaveLength(3));
  expect(screen.queryByRole('button', { name: 'Connect Gmail' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Connect Outlook' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Connect Google Drive' })).toBeNull();
  expect(gmailAction).not.toHaveBeenCalled();
  expect(outlookEmailAction).not.toHaveBeenCalled();
  expect(driveAction).not.toHaveBeenCalled();
});

it('shows no operational Slack session when only its status route was attempted', async () => {
  const connector = vi.fn(unavailable);
  render(<SlackPlugin connector={connector} locked={false} onWorking={() => {}} onClose={() => {}}/>);
  await screen.findByText('This connector is disabled in the default build.');
  expect(connector).toHaveBeenCalledExactlyOnceWith({ action: 'status' });
  expect(screen.queryByRole('button', { name: 'Review post in Windows' })).toBeNull();
});
