import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { baseline, fakeBridge, saved } from './test-fixtures';

afterEach(cleanup);

const removeButton = () => screen.getByRole('button', { name: 'Remove this conversation from history…' }) as HTMLButtonElement;
const refreshButton = () => screen.getByRole('button', { name: 'Refresh saved history' });
const removedMessage = /Removed from visible history\./;
const unknownMessage = /The removal could not be verified\. Refresh saved history before trying again\./;
const keepDraft = () => screen.getByRole('textbox', { name: 'Message for Aster' }) as HTMLTextAreaElement;
const historyNavigation = () => screen.getByRole('navigation', { name: 'Saved conversations' });

async function openRemoval() {
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  await userEvent.click(screen.getByRole('button', { name: 'Local data' }));
  await userEvent.click(removeButton());
}
async function closeSettings() {
  await userEvent.click(screen.getByRole('button', { name: 'Close dialogue' }));
}

describe('history removal receipts and read-only recovery (A25-01 / A25-02)', () => {
  it.each([null, [], {}, { deleted: 'false' }, { deleted: 1 }, { deleted: true, extra: false }].map(value => ({ value })))(
    'keeps the selected conversation after an incompatible host receipt %j', async ({ value }) => {
      const fake = fakeBridge(baseline, [saved('first', 'Selected conversation', 2)]);
      vi.mocked(fake.bridge.deleteConversation).mockResolvedValueOnce(value as { deleted: boolean });
      render(<App bridge={fake.bridge}/>);
      await screen.findByText('Reply for first');
      await openRemoval();
      await screen.findByText(unknownMessage);
      expect(removeButton().disabled).toBe(true);
      expect(screen.queryByText(removedMessage)).toBeNull();
      expect(screen.getByText('Reply for first')).toBeTruthy();
      expect(fake.records.has('first')).toBe(true);
      expect(fake.bridge.deleteConversation).toHaveBeenCalledExactlyOnceWith({ conversationId: 'first' });
      expect(fake.bridge.listConversations).toHaveBeenCalledTimes(1);
    });

  it('distinguishes a valid declined receipt from a missing outcome', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Selected conversation', 2)]);
    vi.mocked(fake.bridge.deleteConversation).mockResolvedValueOnce({ deleted: false });
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    await openRemoval();
    await screen.findByText('The conversation was not removed. The native review was not confirmed.');
    expect(screen.getByText('Reply for first')).toBeTruthy();
    expect(fake.records.has('first')).toBe(true);
    expect(fake.bridge.deleteConversation).toHaveBeenCalledTimes(1);
    expect(fake.bridge.listConversations).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Refresh saved history' })).toBeNull();
  });

  it('preserves a committed removal if the history list rejects and retries only the read', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Remove me', 2), saved('second', 'Keep me', 1)]);
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    vi.mocked(fake.bridge.listConversations).mockRejectedValueOnce('history_unavailable');
    await openRemoval();
    await screen.findByText(/Removed from visible history\. The saved history list could not be refreshed\./);
    expect(screen.queryByText('Reply for first')).toBeNull();
    expect(within(historyNavigation()).queryByRole('button', { name: /Remove me/ })).toBeNull();
    expect(fake.records.has('first')).toBe(false);
    expect(fake.bridge.loadConversation).toHaveBeenCalledTimes(1);
    await userEvent.click(refreshButton());
    await screen.findByText('Reply for second');
    expect(await screen.findByText(removedMessage)).toBeTruthy();
    expect(fake.bridge.deleteConversation).toHaveBeenCalledExactlyOnceWith({ conversationId: 'first' });
  });

  it('removes immediately and rejects a delayed or contradictory history list', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Remove me', 2), saved('second', 'Keep me', 1)]);
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    let settle: (value: Awaited<ReturnType<typeof fake.bridge.listConversations>>) => void = () => {};
    vi.mocked(fake.bridge.listConversations).mockImplementationOnce(() => new Promise(resolve => { settle = resolve; }));
    await openRemoval();
    await waitFor(() => expect(screen.queryByText('Reply for first')).toBeNull());
    expect(within(historyNavigation()).queryByRole('button', { name: /Remove me/ })).toBeNull();
    await act(async () => settle([{ id: 'first', title: 'Remove me', updatedAt: 2, entryCount: 2 }]));
    await screen.findByText(/Removed from visible history\. The saved history list could not be refreshed\./);
    expect(within(historyNavigation()).queryByRole('button', { name: /Remove me/ })).toBeNull();
    expect(fake.bridge.loadConversation).toHaveBeenCalledTimes(1);
    expect(fake.bridge.deleteConversation).toHaveBeenCalledTimes(1);
  });

  it('reports failure to open the next conversation without claiming removal failed; retains other drafts', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Remove me', 2), saved('second', 'Keep me', 1)]);
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    await userEvent.click(within(historyNavigation()).getByRole('button', { name: /Keep me/ }));
    await screen.findByText('Reply for second');
    await userEvent.type(keepDraft(), 'independent draft');
    await userEvent.click(within(historyNavigation()).getByRole('button', { name: /Remove me/ }));
    await screen.findByText('Reply for first');
    vi.mocked(fake.bridge.loadConversation).mockRejectedValueOnce('history_unavailable');
    await openRemoval();
    await screen.findByText(/Removed from visible history\. The next conversation could not be opened\./);
    expect(screen.queryByText('Reply for first')).toBeNull();
    expect(removeButton().disabled).toBe(true);
    await userEvent.click(refreshButton());
    await screen.findByText('Reply for second');
    expect(keepDraft().value).toBe('independent draft');
    expect(fake.bridge.deleteConversation).toHaveBeenCalledExactlyOnceWith({ conversationId: 'first' });
  });

  it('filters a previously removed ID from a later history refresh', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Earlier removed', 3), saved('second', 'Remove next', 2), saved('third', 'Keep me', 1)]);
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    await openRemoval();
    await screen.findByText('Reply for second');
    await closeSettings();
    vi.mocked(fake.bridge.listConversations).mockResolvedValueOnce([
      { id: 'first', title: 'Earlier removed', updatedAt: 3, entryCount: 2 },
      { id: 'third', title: 'Keep me', updatedAt: 1, entryCount: 2 },
    ]);
    await openRemoval();
    await screen.findByText('Reply for third');
    expect(within(historyNavigation()).queryByRole('button', { name: /Earlier removed/ })).toBeNull();
    expect(fake.bridge.deleteConversation).toHaveBeenCalledTimes(2);
  });

  it('does not apply a late removal receipt to a replacement host', async () => {
    const old = fakeBridge(baseline, [saved('shared', 'Old account', 3)]);
    const current = fakeBridge(baseline, [saved('shared', 'Different host conversation', 3)]);
    let settle: (value: { deleted: boolean }) => void = () => {};
    vi.mocked(old.bridge.deleteConversation).mockImplementationOnce(() => new Promise(resolve => { settle = resolve; }));
    const screenRender = render(<App bridge={old.bridge}/>);
    await screen.findByText('Reply for shared');
    await openRemoval();
    await waitFor(() => expect(old.bridge.deleteConversation).toHaveBeenCalledTimes(1));
    screenRender.rerender(<App bridge={current.bridge}/>);
    await within(historyNavigation()).findByRole('button', { name: /Different host conversation/ });
    await act(async () => settle({ deleted: true }));
    expect(screen.queryByText(removedMessage)).toBeNull();
    expect(within(historyNavigation()).getByRole('button', { name: /Different host conversation/ })).toBeTruthy();
    expect(current.records.has('shared')).toBe(true);
    expect(current.bridge.deleteConversation).not.toHaveBeenCalled();
  });

  it('does not infer a commit from receipt loss and can check the visible list without a second removal', async () => {
    const fake = fakeBridge(baseline, [saved('first', 'Remove me', 2)]);
    vi.mocked(fake.bridge.deleteConversation).mockImplementationOnce(async () => {
      fake.records.delete('first');
      throw new Error('response lost after native work');
    });
    render(<App bridge={fake.bridge}/>);
    await screen.findByText('Reply for first');
    await openRemoval();
    await screen.findByText(unknownMessage);
    expect(screen.getByText('Reply for first')).toBeTruthy();
    expect(screen.queryByText(removedMessage)).toBeNull();
    await userEvent.click(refreshButton());
    await screen.findByText(/The conversation is no longer listed\. The removal receipt was not verified\./);
    expect(screen.queryByText('Reply for first')).toBeNull();
    expect(fake.bridge.deleteConversation).toHaveBeenCalledExactlyOnceWith({ conversationId: 'first' });
  });
});
