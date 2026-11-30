import { act, cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ReleaseCheckStatus, validReleaseCheckStatus } from './ReleaseCheckStatus';
import { fakeBridge } from './test-fixtures';
import type { ReleaseCheckSnapshot } from './types';

const unchecked: ReleaseCheckSnapshot = { protocolVersion: 1, latestCheck: 'not_checked', deadlineUnix: null };
const unavailable: ReleaseCheckSnapshot = { ...unchecked, latestCheck: 'unavailable', deadlineUnix: 1_796_774_400 };
afterEach(cleanup);

describe('read-only Windows release status', () => {
  it('accepts only the closed version-1 status and well-formed timestamp', () => {
    expect(validReleaseCheckStatus(unchecked)).toBe(true);
    expect(validReleaseCheckStatus(unavailable)).toBe(true);
    for (const value of [
      null, { ...unchecked, protocolVersion: 2 }, { ...unchecked, url: 'https://example.invalid/' },
      { ...unchecked, latestCheck: ['unavailable'] }, { ...unchecked, latestCheck: 'toString' },
      { ...unchecked, latestCheck: 'newer_installer_observed' },
      ...[-1, 0, Number.NaN, 0.5, '1000', Number.MAX_SAFE_INTEGER].map(deadlineUnix => ({ ...unchecked, deadlineUnix })),
    ]) expect(validReleaseCheckStatus(value)).toBe(false);
  });

  it('distinguishes unchecked, empty success and unavailable, without hiding prior expiry', async () => {
    const { bridge } = fakeBridge();
    bridge.getReleaseCheckStatus = vi.fn()
      .mockResolvedValueOnce(unchecked)
      .mockResolvedValueOnce({ ...unchecked, latestCheck: 'no_newer_installer' })
      .mockResolvedValueOnce(unavailable);
    const user = userEvent.setup();
    render(<ReleaseCheckStatus bridge={bridge}/>);
    await screen.findByText('No release check has completed in this session.');
    await user.click(screen.getByRole('button', { name: 'Read local release status' }));
    await screen.findByText('The last check found no qualifying newer stable Windows installer.');
    await user.click(screen.getByRole('button', { name: 'Read local release status' }));
    await screen.findByText('The release check was unavailable. A newer installer may still exist.');
    expect(screen.getByText('Previously confirmed expiry (UTC):', { exact: false })).toBeTruthy();
    expect(screen.getByText('This view does not contact GitHub, download or install updates.')).toBeTruthy();
    expect(bridge.getReleaseCheckStatus).toHaveBeenCalledTimes(3);
    expect(bridge.getStatus).not.toHaveBeenCalled();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it('rejects late results from an earlier bridge and a malformed current result', async () => {
    const first = fakeBridge().bridge, next = fakeBridge().bridge;
    let resolveEarlier!: (value: ReleaseCheckSnapshot) => void;
    first.getReleaseCheckStatus = vi.fn(() => new Promise<ReleaseCheckSnapshot>(resolve => { resolveEarlier = resolve; }));
    next.getReleaseCheckStatus = vi.fn().mockResolvedValue({ ...unchecked, latestCheck: 'authorised' });
    const view = render(<ReleaseCheckStatus bridge={first}/>);
    await act(async () => { await Promise.resolve(); });
    view.rerender(<ReleaseCheckStatus bridge={next}/>);
    await screen.findByText('The local release status could not be verified.');
    await act(async () => { resolveEarlier(unavailable); });
    expect(screen.getByText('The local release status could not be verified.')).toBeTruthy();
    expect(screen.queryByText('Previously confirmed expiry (UTC):', { exact: false })).toBeNull();
  });
});
