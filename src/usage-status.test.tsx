import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it } from 'vitest';
import { App } from './App';
import { UsageStatus } from './UsageStatus';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(cleanup);

const octoberReset = { period: '2026-10', monthResetsAt: Date.UTC(2026, 10, 1) / 1000 };

it('shows real remaining and settled amounts separately in the only Usage tab', async () => {
  const budget = {
    ...baseline.budget, ...octoberReset, spentNanoGbp: '80100000000', reservedNanoGbp: '4450000000',
    remainingNanoGbp: '4450000000', warningLevel: 1 as const,
  };
  const fake = fakeBridge({ ...baseline, budget });
  render(<App bridge={fake.bridge}/>);
  await screen.findByRole('alert');
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  const view = within(screen.getByRole('dialog'));
  expect(view.queryByRole('button', { name: 'Providers' })).toBeNull();
  expect(view.getByRole('button', { name: 'Usage' }).getAttribute('aria-current')).toBe('page');
  expect(view.getByRole('heading', { name: 'Provider billing profile' })).toBeTruthy();
  expect(view.getByRole('heading', { name: 'Meta credential' })).toBeTruthy();
  expect(view.getByRole('heading', { name: 'Contributor terms and eligibility' })).toBeTruthy();
  expect(view.getByRole('progressbar', { name: 'Settled spending' }).getAttribute('aria-valuetext')).toBe('90% used');
  expect(view.getByRole('progressbar', { name: 'Available after reservations' }).getAttribute('aria-valuetext')).toBe('5% left');
  expect(view.getByText('£4.45 reserved for pending requests.')).toBeTruthy();
  expect(view.getByText(/Resets 1 Nov 2026.*00:00 \(London time\)/)).toBeTruthy();
  expect(fake.bridge.configureBudget).not.toHaveBeenCalled();
  expect(fake.bridge.configureMonthlyBudget).not.toHaveBeenCalled();
  expect(fake.bridge.sendMessage).not.toHaveBeenCalled();
});

it('does not round to 100% prematurely and keeps the host stop authoritative', () => {
  const style = { ...baseline.budget, ...octoberReset, warningLevel: 2 as const, spentNanoGbp: '88999999999', remainingNanoGbp: '1' };
  const { rerender } = render(<UsageStatus budget={style}/>);
  expect(screen.getByRole('progressbar', { name: 'Settled spending' }).getAttribute('aria-valuetext')).toBe('99.99% used');
  expect(screen.getByRole('progressbar', { name: 'Available after reservations' }).getAttribute('aria-valuetext')).toBe('Less than 0.01% left');
  expect(screen.getByText('Second monthly spending warning.')).toBeTruthy();
  rerender(<UsageStatus budget={{ ...style, limitReached: true, remainingNanoGbp: '0', requiresReconciliation: true }}/>);
  expect(screen.getByText(/New provider calls are blocked/)).toBeTruthy();
  expect(screen.getByText(/do not override the host's restrictions/)).toBeTruthy();
  expect(screen.getByRole('progressbar', { name: 'Available after reservations' }).getAttribute('aria-valuetext')).toBe('0% left');
});

it('shows no inferred percentage when the local budget is unconfigured or unavailable', () => {
  const { rerender } = render(<UsageStatus/>);
  expect(screen.getByText('Current monthly usage is unavailable.')).toBeTruthy();
  expect(screen.queryByRole('progressbar')).toBeNull();
  rerender(<UsageStatus budget={{ ...baseline.budget, ...octoberReset, monthlyPolicy: null }}/>);
  expect(screen.getByText(/No monthly limit is set/)).toBeTruthy();
  expect(screen.queryByRole('progressbar')).toBeNull();
});

it('takes a missing-key shortcut to Usage with provider settings above the monthly policy and bars last, without calling the provider', async () => {
  const fake = fakeBridge({ ...baseline, configured: false, credentialValidation: 'missing', availability: 'needs_credential' });
  render(<App bridge={fake.bridge}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Open Settings' }));
  const view = within(screen.getByRole('dialog'));
  expect(view.getByRole('button', { name: 'Set up key in Windows' })).toBeTruthy();
  expect(view.queryByRole('button', { name: 'Providers' })).toBeNull();
  const terms = view.getByRole('heading', { name: 'Contributor terms and eligibility' });
  const credential = view.getByRole('heading', { name: 'Meta credential' });
  const billing = view.getByRole('heading', { name: 'Provider billing profile' });
  const monthly = view.getByRole('heading', { name: 'Monthly spending policy' });
  const bars = view.getByRole('heading', { name: 'Monthly usage' });
  for (const [first, second] of [[terms, credential], [credential, billing], [billing, monthly], [monthly, bars]]) {
    expect(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  }
  expect(view.getByLabelText('Monthly limit (£)')).toBeTruthy();
  expect(fake.bridge.configureCredential).not.toHaveBeenCalled();
  expect(fake.bridge.verifyCredential).not.toHaveBeenCalled();
});
