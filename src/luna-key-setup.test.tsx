import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { baseline, fakeBridge } from './test-fixtures';
import type { AppStatus } from './types';

afterEach(cleanup);

const needsKey: AppStatus = { ...baseline, configured: false, credentialValidation: 'missing', availability: 'needs_credential' };
const unsent = '  Explain the ocean tides.  ';
const draft = () => screen.getByRole('textbox', { name: 'Message for Aster' });
const send = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Send message' });
function activationHarness() {
  const fake = fakeBridge(needsKey);
  let status = needsKey;
  vi.mocked(fake.bridge.getStatus).mockImplementation(async () => structuredClone(status));
  return { ...fake, setStatus: (next: AppStatus) => { status = next; } };
}
async function openSetup() {
  await userEvent.click(await screen.findByRole('button', { name: 'Open Settings' }));
  return within(screen.getByRole('dialog'));
}

it('returns a verified, ready account to its exact draft without a second validation, restart or automatic send', async () => {
  const app = activationHarness();
  let finish!: () => void;
  vi.mocked(app.bridge.configureCredential).mockImplementation(() => new Promise(resolve => {
    finish = () => { app.setStatus(baseline); resolve({ configured: true }); };
  }));
  vi.mocked(app.bridge.sendMessage).mockRejectedValue('review_denied');
  render(<App bridge={app.bridge}/>);
  await screen.findByRole('button', { name: 'Open Settings' });
  fireEvent.change(draft(), { target: { value: unsent } });
  expect(send().disabled).toBe(true);
  const settings = await openSetup();
  expect(settings.getByText(/permission to verify model access/i)).toBeTruthy();
  expect(settings.queryByRole('textbox', { name: /API key/i })).toBeNull();
  await userEvent.click(settings.getByRole('button', { name: 'Set up key in Windows' }));
  expect(app.bridge.configureCredential).toHaveBeenCalledExactlyOnceWith();
  expect(screen.queryByRole('button', { name: 'Return to chat' })).toBeNull();
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
  await act(async () => finish());
  expect(settings.queryByRole('button', { name: 'Validate key in Windows' })).toBeNull();
  await userEvent.click(settings.getByRole('button', { name: 'Return to chat' }));
  await waitFor(() => expect(document.activeElement).toBe(draft()));
  expect(draft()).toHaveProperty('value', unsent);
  expect(send().disabled).toBe(false);
  expect(app.bridge.verifyCredential).not.toHaveBeenCalled();
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
  await userEvent.click(send());
  await screen.findByText(/disclosure review was declined/i);
  expect(app.bridge.sendMessage).toHaveBeenCalledOnce();
  const [input] = vi.mocked(app.bridge.sendMessage).mock.calls[0];
  expect(input).toMatchObject({ message: unsent, reasoningEffort: 'medium', attachmentIds: [] });
  expect(Object.keys(input).sort()).toEqual(['attachmentIds','conversationId','message','modelId','reasoningEffort','requestId']);
  expect(draft()).toHaveProperty('value', unsent);
});

it('keeps verified credentials blocked until the host separately confirms terms and spending', async () => {
  const app = activationHarness();
  const beforeTerms: AppStatus = { ...baseline, availability: 'needs_terms', contributor: { ...baseline.contributor, accepted: false, eligible: false }, budget: { ...baseline.budget, configured: false, fiscalProfileConfigured: false } };
  const beforeBudget: AppStatus = { ...beforeTerms, availability: 'needs_budget', contributor: baseline.contributor };
  vi.mocked(app.bridge.configureCredential).mockImplementation(async () => { app.setStatus(beforeTerms); return { configured: true }; });
  vi.mocked(app.bridge.acceptContributorTerms).mockImplementation(async () => { app.setStatus(beforeBudget); return { accepted: true }; });
  render(<App bridge={app.bridge}/>);
  const settings = await openSetup();
  await userEvent.click(settings.getByRole('button', { name: 'Set up key in Windows' }));
  await settings.findByText('Next: review OpenAI data use and eligibility in Windows.');
  expect(settings.queryByRole('button', { name: 'Return to chat' })).toBeNull();
  expect(app.bridge.acceptContributorTerms).not.toHaveBeenCalled();
  expect(app.bridge.configureBudget).not.toHaveBeenCalled();
  expect(app.bridge.configureMonthlyBudget).not.toHaveBeenCalled();
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
  await userEvent.click(settings.getByRole('button', { name: 'Review terms and eligibility in Windows' }));
  await settings.findByText('Next: review the provider billing profile and monthly spending policy.');
  expect(settings.queryByRole('button', { name: 'Return to chat' })).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Close dialogue' }));
  fireEvent.change(draft(), { target: { value: unsent } });
  expect(send().disabled).toBe(true);
  expect(app.bridge.verifyCredential).not.toHaveBeenCalled();
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
});

it.each(['invalid', 'unavailable'] as const)('does not activate chat when the refreshed key proof is %s', async credentialValidation => {
  const app = activationHarness();
  vi.mocked(app.bridge.configureCredential).mockImplementation(async () => {
    app.setStatus({ ...needsKey, configured: true, credentialValidation });
    return { configured: true }; // Storage alone is not verification.
  });
  render(<App bridge={app.bridge}/>);
  const settings = await openSetup();
  await userEvent.click(settings.getByRole('button', { name: 'Set up key in Windows' }));
  await settings.findByText(credentialValidation === 'invalid'
    ? /Next: replace the key/i
    : /Next: retry validation/i);
  expect(settings.queryByRole('button', { name: 'Return to chat' })).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Close dialogue' }));
  fireEvent.change(draft(), { target: { value: unsent } });
  expect(send().disabled).toBe(true);
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
});

it('disables sending on external revocation after focus returns while preserving the draft', async () => {
  const app = activationHarness();
  app.setStatus(baseline);
  render(<App bridge={app.bridge}/>);
  await screen.findByText('Ready for separately reviewed requests.');
  fireEvent.change(draft(), { target: { value: unsent } });
  expect(send().disabled).toBe(false);
  app.setStatus(needsKey);
  fireEvent(window, new Event('focus'));
  await screen.findByRole('button', { name: 'Open Settings' });
  expect(draft()).toHaveProperty('value', unsent);
  expect(send().disabled).toBe(true);
  expect(app.bridge.sendMessage).not.toHaveBeenCalled();
});

it.each(['qualification_required', 'unsupported'] as const)('does not ask for a key when the host reports %s', async availability => {
  const fake = fakeBridge({ ...needsKey, availability, credentialAvailable: availability === 'unsupported' });
  render(<App bridge={fake.bridge}/>);
  const settings = await openSetup();
  expect(settings.queryByText(/permission to verify model access|configure and validate an OpenAI API key/i)).toBeNull();
  expect(settings.getByRole<HTMLButtonElement>('button', { name: 'Live provider unavailable' }).disabled).toBe(true);
  expect(settings.getByRole<HTMLButtonElement>('button', { name: 'Validate key in Windows' }).disabled).toBe(true);
  expect(fake.bridge.configureCredential).not.toHaveBeenCalled();
  expect(fake.bridge.verifyCredential).not.toHaveBeenCalled();
});
