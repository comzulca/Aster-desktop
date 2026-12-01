import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { BlenderPreview } from './BlenderPreview';
import { fakeBridge } from './test-fixtures';

afterEach(cleanup);

it('only requests a render following a user action and discards a stale preview on cancellation', async () => {
  const { bridge } = fakeBridge();
  const call = vi.fn().mockResolvedValueOnce({ installation: 'Blender 4.5', pngBase64: 'iVBORw0KGgo=' })
    .mockRejectedValueOnce('cancelled');
  bridge.renderBlenderPreview = call;
  render(<BlenderPreview bridge={bridge} locked={false} onWorking={() => {}}/>);
  expect(call).not.toHaveBeenCalled();
  const button = screen.getByRole('button', { name: 'Render test scene' });
  await userEvent.click(button);
  expect(call.mock.calls).toEqual([[]]);
  const image = await screen.findByRole('img');
  expect(screen.queryByText('Blender 4.5 completed the test render.')).toBeNull();
  fireEvent.load(image);
  expect(screen.getByText('Blender 4.5 completed the test render.')).toBeTruthy();
  await userEvent.click(button);
  expect(await screen.findByText('Render cancelled.')).toBeTruthy();
  expect(screen.queryByRole('img')).toBeNull();
});

it('rejects foreign receipt fields and never shows an unverified image', async () => {
  const { bridge } = fakeBridge();
  bridge.renderBlenderPreview = vi.fn().mockResolvedValue({
    installation: 'Blender 5.2', pngBase64: 'iVBORw0KGgo=', url: 'https://example.invalid/',
  });
  render(<BlenderPreview bridge={bridge} locked={false} onWorking={() => {}}/>);
  await userEvent.click(screen.getByRole('button', { name: 'Render test scene' }));
  expect(await screen.findByText('The local render could not be verified.')).toBeTruthy();
  expect(screen.queryByRole('img')).toBeNull();
});

it('disables execution when the host route is absent', () => {
  render(<BlenderPreview bridge={fakeBridge().bridge} locked={false} onWorking={() => {}}/>);
  expect((screen.getByRole('button') as HTMLButtonElement).disabled).toBe(true);
});

it('does not claim completion when the returned PNG cannot be displayed', async () => {
  const { bridge } = fakeBridge();
  bridge.renderBlenderPreview = vi.fn().mockResolvedValue({
    installation: 'Blender 4.5', pngBase64: 'iVBORw0KGgo=',
  });
  render(<BlenderPreview bridge={bridge} locked={false} onWorking={() => {}}/>);
  await userEvent.click(screen.getByRole('button', { name: 'Render test scene' }));
  fireEvent.error(await screen.findByRole('img'));
  expect(screen.getByText('The local render could not be verified.')).toBeTruthy();
  expect(screen.queryByText('Blender 4.5 completed the test render.')).toBeNull();
  expect(screen.queryByRole('img')).toBeNull();
});
