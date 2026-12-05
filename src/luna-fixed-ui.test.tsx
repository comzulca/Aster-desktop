import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(cleanup);

it('admits a user draft to native review without supplying a content class or automatically retrying', async () => {
  const fake = fakeBridge();
  vi.mocked(fake.bridge.sendMessage).mockRejectedValue('disclosure_denied');
  render(<App bridge={fake.bridge}/>);
  await screen.findByText('Ready for separately reviewed requests.');
  const area = screen.getByRole('textbox', { name: 'Message for Aster' });
  const message = '  Explain why leaves change colour.  ';
  fireEvent.change(area, { target: { value: message } });
  const send = screen.getByRole('button', { name: 'Send message' });
  expect(send).toHaveProperty('disabled', false);
  await userEvent.click(send);
  await screen.findByText('The native disclosure review was declined. Nothing was sent.');
  expect(fake.bridge.sendMessage).toHaveBeenCalledTimes(1);
  const [input] = vi.mocked(fake.bridge.sendMessage).mock.calls[0];
  expect(input).toMatchObject({ message, reasoningEffort: 'medium', attachmentIds: [] });
  expect(input).not.toHaveProperty('dataClass');
  expect(area).toHaveProperty('value', message);
});

it('uses the same decorative chevron for independent Projects and reasoning menus, without the flag or idle footer', async () => {
  render(<App bridge={fakeBridge().bridge}/>);
  await screen.findByText('Ready for separately reviewed requests.');
  const projects = screen.getByRole('button', { name: 'Projects' });
  const effort = screen.getByRole('button', { name: 'Reasoning effort' });
  const chevron = projects.querySelector('svg');
  expect(chevron).not.toBeNull();
  expect(effort.querySelector('svg')?.outerHTML).toBe(chevron?.outerHTML);
  expect(screen.queryByRole('img', { name: 'English (United Kingdom)' })).toBeNull();
  expect(document.querySelector('.composer-zone')?.lastElementChild).toBe(document.querySelector('.composer'));
  await userEvent.click(effort);
  const menu = screen.getByRole('menu', { name: 'Reasoning effort options' });
  expect(within(menu).getAllByRole('menuitemradio')).toHaveLength(5);
  expect(within(menu).queryByRole('menuitem', { name: 'Classify content' })).toBeNull();
  expect(projects.getAttribute('aria-expanded')).toBe('true');
  await userEvent.keyboard('{Escape}');
  expect(effort).toBe(document.activeElement);
  await userEvent.click(projects);
  expect(projects.getAttribute('aria-expanded')).toBe('false');
  expect(effort.getAttribute('aria-expanded')).toBe('false');
});

it('moves actionable budget and length guidance above the composer while keeping the send guards', async () => {
  render(<App bridge={fakeBridge({ ...baseline, availability: 'needs_budget' }).bridge}/>);
  const action = await screen.findByRole('button', { name: 'Review spending policy' });
  const input = screen.getByRole('textbox', { name: 'Message for Aster' });
  const composer = input.closest('.composer')!;
  expect(Boolean(action.compareDocumentPosition(composer) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(true);
  fireEvent.change(input, { target: { value: 'é'.repeat(16_385) } });
  const error = await screen.findByText(/Message is too long/);
  expect(input.getAttribute('aria-describedby')?.split(' ')).toContain(error.id);
  expect(Boolean(error.compareDocumentPosition(composer) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(true);
  await waitFor(() => expect(screen.getByRole('button', { name: 'Send message' })).toHaveProperty('disabled', true));
});

it('does not offer to add provider credentials or write new consent from offline engineering', async () => {
  const fake = fakeBridge({ ...baseline, availability: 'qualification_required', credentialAvailable: false, configured: false, credentialValidation: 'missing' });
  render(<App bridge={fake.bridge}/>);
  await screen.findByText('Live GPT-6 Luna access is disabled in this engineering build. No API key is required.');
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  const settings = within(screen.getByRole('dialog'));
  const review = settings.getByRole('button', { name: 'Review terms and eligibility in Windows' });
  expect(review).toHaveProperty('disabled', true);
  expect(settings.getByRole('button', { name: 'Live provider unavailable' })).toHaveProperty('disabled', true);
  expect(settings.getByRole('button', { name: 'Validate key in Windows' })).toHaveProperty('disabled', true);
  await userEvent.click(review);
  expect(fake.bridge.acceptContributorTerms).not.toHaveBeenCalled();
  expect(fake.bridge.verifyCredential).not.toHaveBeenCalled();
});
