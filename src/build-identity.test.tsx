import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { App } from './App';
import { buildIdentityFrom } from './build-identity';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);

describe('build identity is passive and distinguishes an unverified checkout', () => {
  const revision = '6'.repeat(40);
  it.each(['unsigned-engineering-build', 'unsigned-engineering-candidate'] as const)(
    'accepts the exact source revision for %s', (kind) => {
      expect(buildIdentityFrom(revision, kind)).toEqual({ kind, revision });
    },
  );
  it.each([
    ['f'.repeat(39), 'unsigned-engineering-build'],
    ['f'.repeat(39) + '\n', 'unsigned-engineering-build'],
    ['F'.repeat(40), 'unsigned-engineering-build'],
    [undefined, 'unsigned-engineering-build'],
    [revision, undefined],
    [revision, 'signed-production'],
  ])('rejects unsupported or incomplete build metadata', (source, kind) => {
    expect(() => buildIdentityFrom(source, kind)).toThrow('Invalid Aster engineering build identity');
  });
  it('shows the same version and explicit no-revision fallback from Help and Settings', async () => {
    const { bridge } = fakeBridge();
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await user.click(screen.getByRole('button', { name: 'Help' }));
    await user.click(await screen.findByRole('menuitem', { name: 'About Aster' }));
    let dialog = await screen.findByRole('dialog', { name: 'About Aster' });
    expect(within(dialog).getByText('Aster Desktop v0.2.5.6')).toBeTruthy();
    expect(within(dialog).getByText(/Build type: Development build/)).toBeTruthy();
    expect(within(dialog).getByText('Source commit: Not recorded')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Close dialogue' }));
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    dialog = await screen.findByRole('dialog', { name: 'Settings and privacy' });
    await user.click(within(dialog).getByRole('button', { name: 'About' }));
    expect(within(dialog).getByText('Aster Desktop v0.2.5.6')).toBeTruthy();
    expect(within(dialog).getByText('Source commit: Not recorded')).toBeTruthy();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });
});
