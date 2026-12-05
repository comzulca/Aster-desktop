import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { App } from './App';
import { baseline, fakeBridge } from './test-fixtures';

afterEach(cleanup);
const missingCredential = { ...baseline, configured: false, credentialValidation: 'missing' as const, availability: 'needs_credential' as const };

it('uses the compact setup layout only for the empty credential-blocked chat', async () => {
  render(<App bridge={fakeBridge(missingCredential).bridge}/>);
  await screen.findByText('Configure and validate an OpenAI API key in Settings before starting a conversation.');
  const input = screen.getByRole('textbox', { name: 'Message for Aster' });
  const composer = input.closest('.composer-zone')!;
  expect(composer.getAttribute('data-credential-prompt')).toBe('true');
  expect(input.getAttribute('aria-describedby')).toBe('composer-guidance');
  fireEvent.change(input, { target: { value: 'Synthetic draft' } });
  expect(composer.hasAttribute('data-credential-prompt')).toBe(false);
  expect(screen.getByRole('button', { name: 'Send message' })).toHaveProperty('disabled', true);
  fireEvent.change(input, { target: { value: '' } });
  expect(composer.getAttribute('data-credential-prompt')).toBe('true');
});

it('keeps keyboard guidance accessible without a visible idle footer', async () => {
  render(<App bridge={fakeBridge(baseline).bridge}/>);
  await waitFor(() => expect(screen.getByText('Ready for separately reviewed requests.')).toBeTruthy());
  const area = screen.getByRole('textbox', { name: 'Message for Aster' });
  expect(area.closest('.composer-zone')?.hasAttribute('data-credential-prompt')).toBe(false);
  expect(area.closest('.composer-zone')?.lastElementChild?.className).toBe('composer');
  expect(document.getElementById(area.getAttribute('aria-describedby')!)?.className).toBe('visually-hidden');
});
