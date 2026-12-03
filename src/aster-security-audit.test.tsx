import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { Customization } from './Customization';
import { fakeBridge } from './test-fixtures';

it('offers the immutable defensive guide in Skills without mutating an earlier local copy', async () => {
  const old = { id: 'skill:aster-security-audit', kind: 'skill' as const, name: 'Aster_security_audit',
    description: 'Old local copy', enabled: true, readOnly: false, availability: 'instructions-only' as const, entryRevision: 1 };
  const getCustomization = vi.fn(async () => ({ revision: 1, entries: [old] }));
  const getCustomizationPackage = vi.fn();
  const saveCustomization = vi.fn();
  const importCustomization = vi.fn();
  const setCustomizationEnabled = vi.fn();
  const sendMessage = vi.fn();
  render(<Customization locked={false} bridge={{ ...fakeBridge().bridge, getCustomization, getCustomizationPackage,
    saveCustomization, importCustomization, setCustomizationEnabled, sendMessage }}/>);
  await screen.findByText('Editable local copy; separate from the built-in guide.');
  fireEvent.click(screen.getByRole('button', { name: 'View Aster_security_audit' }));
  fireEvent.click(screen.getByText('Defensive audit guide', { selector: 'summary' }));
  const guide = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Defensive audit guide' });
  expect(guide.readOnly).toBe(true);
  expect(guide.value).toContain('Do not create exploit samples');
  fireEvent.click(screen.getByRole('button', { name: 'Load synthetic example' }));
  const record = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Audit record JSON' });
  fireEvent.click(screen.getByRole('button', { name: 'Validate audit record' }));
  const report = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Audit report' });
  expect(report.readOnly).toBe(true);
  expect(report.value).toContain('needs_validation: 1');
  fireEvent.change(screen.getByRole('combobox', { name: 'Audit output' }), { target: { value: 'unresolved' } });
  expect(report.value).toContain('The exact installer receipt is unavailable');
  fireEvent.change(record, { target: { value: '{' } });
  expect(screen.queryByRole('textbox', { name: 'Audit report' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Validate audit record' }));
  expect(screen.getByRole('alert').textContent).toContain('Enter valid JSON');

  expect(screen.getByRole<HTMLInputElement>('switch', { name: 'Enable Aster_security_audit' }).checked).toBe(true);
  fireEvent.change(screen.getByRole('searchbox', { name: 'Search skills' }), { target: { value: 'security audit' } });
  expect(screen.getByRole('button', { name: 'Close Aster_security_audit' })).toBeTruthy();
  fireEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  expect(screen.queryByRole('button', { name: /Aster_security_audit/ })).toBeNull();
  fireEvent.click(screen.getByRole('tab', { name: 'Skills' }));
  await waitFor(() => expect(screen.getByRole('button', { name: 'View Aster_security_audit' })).toBeTruthy());
  for (const operation of [getCustomizationPackage, saveCustomization, importCustomization, setCustomizationEnabled, sendMessage])
    expect(operation).not.toHaveBeenCalled();
});
