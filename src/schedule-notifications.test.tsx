import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { fakeBridge } from './test-fixtures';
import { confirmsScheduleUpdate, parseUtcMinute, validScheduleSnapshot, type ScheduleSnapshot, type ScheduleUpdate, type ScheduledTask } from './schedule-tasks';

afterEach(cleanup);

it('opens Scheduled Tasks from the first Settings section (T-121)', async () => {
  const { bridge } = fakeBridge();
  render(<App bridge={bridge}/>);
  await userEvent.click(screen.getByRole('button', { name: 'Settings' }));
  const sections = within(screen.getByRole('navigation', { name: 'Settings sections' })).getAllByRole('button');
  expect(sections[0].textContent).toBe('Notifications');
  expect(sections[1].textContent).toBe('Personalization');
  expect(sections.map(section => section.textContent)).toContain('Usage');
  expect(sections.map(section => section.textContent)).not.toContain('Providers');
  await userEvent.click(sections[0]);
  expect(screen.getByRole('heading', { name: 'Scheduled Tasks' })).toBeTruthy();
});

const atInput = '2090-05-07T11:15';
const future = parseUtcMinute(atInput)!;
const id = '1'.repeat(32);
const dueAt = parseUtcMinute('2026-01-03T09:00')!;
const dueTask: ScheduledTask = {
  id, plan: { title: 'Read the figures', details: 'Summarise the synthetic figures.', startsAt: dueAt, repeat: 'once' },
  paused: false, nextAt: null, unreadAt: dueAt,
};
const upcomingTask: ScheduledTask = {
  id: '2'.repeat(32), plan: { title: 'Review notes', details: '', startsAt: future, repeat: 'once' },
  paused: false, nextAt: future, unreadAt: null,
};

function fixture(tasks: ScheduledTask[] = []) {
  const { bridge } = fakeBridge();
  let snapshot: ScheduleSnapshot = { schemaVersion: 1, revision: 0, tasks };
  const get = vi.fn(async () => structuredClone(snapshot));
  const update = vi.fn(async ({ expectedRevision, action }: ScheduleUpdate) => {
    if (expectedRevision !== snapshot.revision) throw 'private_store_conflict';
    const previous = snapshot.tasks;
    let next: ScheduledTask[];
    switch (action.kind) {
      case 'create':
        next = [...previous, { id, plan: action.plan, paused: false, nextAt: action.plan.startsAt, unreadAt: null }];
        break;
      case 'edit':
        next = previous.map(task => task.id === action.id
          ? { ...task, plan: action.plan, nextAt: action.plan.startsAt, unreadAt: null } : task);
        break;
      case 'setPaused':
        next = previous.map(task => task.id === action.id ? { ...task, paused: action.paused } : task);
        break;
      case 'dismiss':
        next = previous.map(task => task.id === action.id && task.unreadAt === action.dueAt ? { ...task, unreadAt: null } : task);
        break;
      case 'remove':
        next = previous.filter(task => task.id !== action.id);
        break;
    }
    snapshot = { ...snapshot, revision: snapshot.revision + 1, tasks: next };
    return structuredClone(snapshot);
  });
  bridge.getScheduledTasks = get;
  bridge.updateScheduledTasks = update;
  return {
    bridge, get, update,
    publish: (next: ScheduledTask[]) => { snapshot = { ...snapshot, revision: snapshot.revision + 1, tasks: next }; },
  };
}

const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;

async function openNotifications() {
  await userEvent.click(button('Settings'));
  await userEvent.click(button('Notifications'));
}

async function beginTask() {
  await screen.findByText('No tasks scheduled.');
  await userEvent.click(button('New scheduled task'));
  fireEvent.change(screen.getByLabelText('Task title'), { target: { value: 'Read results' } });
  fireEvent.change(screen.getByLabelText('Task details (optional)'), { target: { value: 'Inspect the synthetic results.' } });
  fireEvent.change(screen.getByLabelText('First date and time (UTC)'), { target: { value: atInput } });
  await userEvent.selectOptions(screen.getByLabelText('Repeat'), 'weekly');
}

it('creates, pauses, resumes, edits and explicitly removes a UTC schedule (T-122)', async () => {
  const host = fixture();
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await beginTask();
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText('Weekly · Next 2090-05-07 11:15 UTC');
  expect(host.update).toHaveBeenNthCalledWith(1, { expectedRevision: 0, action: {
    kind: 'create', plan: { title: 'Read results', details: 'Inspect the synthetic results.', startsAt: future, repeat: 'weekly' },
  }});
  await userEvent.click(button('Pause task Read results'));
  await screen.findByText('Weekly · Paused');
  await userEvent.click(button('Resume task Read results'));
  await screen.findByText('Weekly · Next 2090-05-07 11:15 UTC');
  await userEvent.click(button('Edit task Read results'));
  fireEvent.change(screen.getByLabelText('Task title'), { target: { value: 'Read the new results' } });
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText('Read the new results');
  expect(host.update).toHaveBeenCalledTimes(4);
  await userEvent.click(button('Remove task Read the new results'));
  await userEvent.click(button('Keep task'));
  expect(host.update).toHaveBeenCalledTimes(4);
  await userEvent.click(button('Remove task Read the new results'));
  await userEvent.click(button('Confirm removal'));
  await screen.findByText('No tasks scheduled.');
  expect(host.update).toHaveBeenNthCalledWith(5, { expectedRevision: 4, action: { kind: 'remove', id } });
  expect(host.bridge.sendMessage).not.toHaveBeenCalled();
});

it('moves keyboard focus to Keep task and restores it to Remove when cancelled', async () => {
  const host = fixture([dueTask]);
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  const remove = await screen.findByRole('button', { name: 'Remove task Read the figures' });
  remove.focus();

  await userEvent.keyboard('{Enter}');
  expect(document.activeElement).toBe(button('Keep task'));

  await userEvent.keyboard('{Enter}');
  expect(screen.queryByRole('group', { name: 'Confirm removal of Read the figures' })).toBeNull();
  expect(document.activeElement).toBe(remove);
  expect(host.update).not.toHaveBeenCalled();
});

it('unlocks schedule actions when a refresh removes the task awaiting confirmation', async () => {
  const host = fixture([dueTask, upcomingTask]);
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await userEvent.click(await screen.findByRole('button', { name: 'Remove task Read the figures' }));
  button('Keep task').focus();
  expect(button('New scheduled task').disabled).toBe(true);

  host.publish([upcomingTask]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });

  expect(screen.queryByRole('group', { name: 'Confirm removal of Read the figures' })).toBeNull();
  const newTask = button('New scheduled task');
  expect(newTask.disabled).toBe(false);
  expect(document.activeElement).toBe(newTask);
  expect(host.update).not.toHaveBeenCalled();

  await userEvent.click(button('Pause task Review notes'));
  expect(host.update).toHaveBeenCalledExactlyOnceWith({
    expectedRevision: 1, action: { kind: 'setPaused', id: upcomingTask.id, paused: true },
  });

  host.publish([dueTask, { ...upcomingTask, paused: true }]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });
  expect(button('Remove task Read the figures').disabled).toBe(false);
  expect(screen.queryByRole('group', { name: 'Confirm removal of Read the figures' })).toBeNull();
});

it('requires fresh confirmation when a refresh retains the selected task at a newer revision', async () => {
  const host = fixture([dueTask]);
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  const remove = await screen.findByRole('button', { name: 'Remove task Read the figures' });
  await userEvent.click(remove);

  host.publish([dueTask, upcomingTask]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });

  expect(screen.getByText('The schedule changed. Keep the task and open its removal confirmation again.')).toBeTruthy();
  expect(button('Confirm removal').disabled).toBe(true);
  await userEvent.click(button('Confirm removal'));
  expect(host.update).not.toHaveBeenCalled();

  await userEvent.click(button('Keep task'));
  await userEvent.click(remove);
  await userEvent.click(button('Confirm removal'));
  expect(host.update).toHaveBeenCalledExactlyOnceWith({
    expectedRevision: 1, action: { kind: 'remove', id: dueTask.id },
  });
});

it('locks schedule actions during removal and recovers after the host reports a conflict', async () => {
  const host = fixture([dueTask, upcomingTask]);
  let rejectRemoval!: (reason: string) => void;
  host.update.mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectRemoval = reject; }));
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await userEvent.click(await screen.findByRole('button', { name: 'Remove task Read the figures' }));
  await userEvent.click(button('Confirm removal'));

  expect(button('New scheduled task').disabled).toBe(true);
  expect(button('Pause task Review notes').disabled).toBe(true);
  expect(button('Keep task').disabled).toBe(true);
  const readsBeforeRefresh = host.get.mock.calls.length;
  host.publish([upcomingTask]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });
  expect(host.get).toHaveBeenCalledTimes(readsBeforeRefresh);

  await act(async () => rejectRemoval('private_store_conflict'));
  await screen.findByText('The schedule changed. Review the refreshed list before trying again.');
  await waitFor(() => expect(button('Pause task Review notes').disabled).toBe(false));
  expect(screen.queryByRole('group', { name: 'Confirm removal of Read the figures' })).toBeNull();
  expect(host.update).toHaveBeenCalledExactlyOnceWith({
    expectedRevision: 0, action: { kind: 'remove', id: dueTask.id },
  });
});

it('shows a due-count without exposing task text and prepares a draft only on request (T-121/T-125)', async () => {
  const host = fixture();
  render(<App bridge={host.bridge}/>);
  await waitFor(() => expect(host.get).toHaveBeenCalled());
  host.publish([dueTask]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });
  await screen.findByText('1 scheduled task is due.');
  expect(screen.queryByText(dueTask.plan.title)).toBeNull();
  expect((screen.getByLabelText('Message for Aster') as HTMLTextAreaElement).value).toBe('');
  await userEvent.click(button('Open Notifications'));
  expect(await screen.findByRole('list', { name: 'Due reminders' })).toBeTruthy();
  await userEvent.click(button('Prepare chat draft for Read the figures'));
  const composer = screen.getByLabelText('Message for Aster') as HTMLTextAreaElement;
  expect(composer.value).toBe(dueTask.plan.details);
  expect(screen.getByText(/then choose Send separately/)).toBeTruthy();
  expect(host.bridge.createConversation).not.toHaveBeenCalled();
  expect(host.bridge.sendMessage).not.toHaveBeenCalled();
  expect(host.update).not.toHaveBeenCalled();
});

it('preserves unsent text and dismisses the exact occurrence only on request (T-124/T-125)', async () => {
  const host = fixture([dueTask]);
  render(<App bridge={host.bridge}/>);
  await screen.findByText('1 scheduled task is due.');
  fireEvent.change(screen.getByLabelText('Message for Aster'), { target: { value: 'Unsent user text' } });
  await userEvent.click(button('Open Notifications'));
  expect(button('Prepare chat draft for Read the figures').disabled).toBe(true);
  await userEvent.click(button('Dismiss reminder for Read the figures'));
  await waitFor(() => expect(screen.queryByRole('list', { name: 'Due reminders' })).toBeNull());
  expect(host.update).toHaveBeenCalledExactlyOnceWith({ expectedRevision: 0, action: { kind: 'dismiss', id, dueAt } });
  await userEvent.click(button('Close dialogue'));
  expect((screen.getByLabelText('Message for Aster') as HTMLTextAreaElement).value).toBe('Unsent user text');
  expect(screen.queryByText('1 scheduled task is due.')).toBeNull();
});

it('keeps a draft open when the host reports a conflict or an unrelated receipt (T-124)', async () => {
  const host = fixture();
  host.update.mockRejectedValueOnce('private_store_conflict');
  host.update.mockResolvedValueOnce({ schemaVersion: 1, revision: 1, tasks: [] });
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await beginTask();
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText('The schedule changed. Review the refreshed list before trying again.');
  expect(host.update).toHaveBeenCalledTimes(1);
  expect((screen.getByLabelText('Task title') as HTMLInputElement).value).toBe('Read results');
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText('Aster could not verify the schedule change. Review the local list before trying again.');
  expect(host.update).toHaveBeenCalledTimes(2);
  expect((screen.getByLabelText('Task title') as HTMLInputElement).value).toBe('Read results');
});

it('refreshes immediately after a stale save even if an older poll is still pending (T-124)', async () => {
  const host = fixture();
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await beginTask();
  let finishOldRead!: (value: ScheduleSnapshot) => void;
  host.get.mockImplementationOnce(() => new Promise(resolve => { finishOldRead = resolve; }));
  await act(async () => { window.dispatchEvent(new Event('focus')); });
  const requestsBeforeSave = host.get.mock.calls.length;
  host.publish([dueTask]);
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText('The schedule changed. Review the refreshed list before trying again.');
  await act(async () => finishOldRead({ schemaVersion: 1, revision: 0, tasks: [] }));
  expect(await screen.findByRole('list', { name: 'Due reminders' })).toBeTruthy();
  expect(host.get).toHaveBeenCalledTimes(requestsBeforeSave + 1);
  expect(host.update).toHaveBeenCalledTimes(1);
  expect((screen.getByLabelText('Task title') as HTMLInputElement).value).toBe('Read results');
});

it('fails closed for malformed host data and keeps ordinary Settings usable (T-124)', async () => {
  const host = fixture();
  host.get.mockResolvedValue({ schemaVersion: 1, revision: 0, tasks: [dueTask, dueTask] });
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await screen.findByText(/The local schedule is unavailable/);
  expect(button('New scheduled task').disabled).toBe(true);
  expect(screen.queryByRole('list', { name: 'Due reminders' })).toBeNull();
  await userEvent.click(button('Personalization'));
  expect(screen.queryByRole('heading', { name: 'Scheduled Tasks' })).toBeNull();
});

it('rejects an otherwise matching write receipt that rewrites a different reminder (T-124)', () => {
  const other = { ...dueTask, id: '2'.repeat(32) };
  const before: ScheduleSnapshot = { schemaVersion: 1, revision: 2, tasks: [dueTask, other] };
  const action: ScheduleUpdate['action'] = { kind: 'dismiss', id: dueTask.id, dueAt };
  const dismissed = { ...dueTask, unreadAt: null };
  const after: ScheduleSnapshot = { schemaVersion: 1, revision: 3, tasks: [dismissed, other] };
  expect(confirmsScheduleUpdate(before, after, action)).toBe(true);
  expect(confirmsScheduleUpdate(before, { ...after, tasks: [dismissed, { ...other, unreadAt: null }] }, action)).toBe(false);
  expect(confirmsScheduleUpdate(before, after, { ...action, dueAt: dueAt - 60 })).toBe(false);
});

it('uses the title for a draft when the optional details contain only whitespace (T-125)', async () => {
  const host = fixture([{ ...dueTask, plan: { ...dueTask.plan, details: '  ' } }]);
  render(<App bridge={host.bridge}/>);
  await userEvent.click(await screen.findByRole('button', { name: 'Open Notifications' }));
  await userEvent.click(button('Prepare chat draft for Read the figures'));
  expect((screen.getByLabelText('Message for Aster') as HTMLTextAreaElement).value).toBe(dueTask.plan.title);
  expect(host.bridge.sendMessage).not.toHaveBeenCalled();
});

it('validates exact UTC calendar minutes independently of the device time zone (T-123)', () => {
  expect(parseUtcMinute('2024-02-29T11:15')).toBe(Date.UTC(2024, 1, 29, 11, 15) / 1000);
  expect(parseUtcMinute('2026-02-29T11:15')).toBeNull();
  expect(parseUtcMinute('2026-03-29T01:30')).toBe(Date.UTC(2026, 2, 29, 1, 30) / 1000);
  expect(parseUtcMinute('2026-03-29T01:30:12')).toBeNull();
  expect(validScheduleSnapshot({ schemaVersion: 1, revision: 1, tasks: [{ ...dueTask, nextAt: dueAt }] })).toBe(false);
});

it('admits monotonic revisions beyond the old journal capacity but rejects unsafe integers', () => {
  expect(validScheduleSnapshot({ schemaVersion: 1, revision: 4097, tasks: [] })).toBe(true);
  expect(validScheduleSnapshot({ schemaVersion: 1, revision: Number.MAX_SAFE_INTEGER + 1, tasks: [] })).toBe(false);
});

it('does not rebase an open editor over a newer version of the same task', async () => {
  const active = { ...dueTask, nextAt: future, unreadAt: null, plan: { ...dueTask.plan, startsAt: future } };
  const host = fixture([active]);
  render(<App bridge={host.bridge}/>);
  await openNotifications();
  await userEvent.click(await screen.findByRole('button', { name: 'Edit task ' + active.plan.title }));
  fireEvent.change(screen.getByLabelText('Task title'), { target: { value: 'My unsubmitted edit' } });
  host.publish([{ ...active, plan: { ...active.plan, title: 'Their saved edit' } }]);
  await act(async () => { window.dispatchEvent(new Event('focus')); });
  await screen.findByText('Their saved edit');
  await userEvent.click(button('Save scheduled task'));
  await screen.findByText(/This task changed in another operation/);
  await userEvent.click(button('Save scheduled task'));
  expect(host.update).not.toHaveBeenCalled();
  expect((screen.getByLabelText('Task title') as HTMLInputElement).value).toBe('My unsubmitted edit');
});

it('returns keyboard focus to Open Notifications after closing Settings', async () => {
  const host = fixture([dueTask]);
  render(<App bridge={host.bridge}/>);
  await screen.findByText('1 scheduled task is due.');
  await userEvent.click(button('View'));
  await userEvent.click(screen.getByRole('menuitem', { name: 'Toggle Sidebar' }));
  expect(screen.queryByRole('complementary', { name: 'Conversation navigation' })).toBeNull();
  const opener = button('Open Notifications');
  await userEvent.click(opener);
  expect(screen.queryByRole('button', { name: 'Open Notifications' })).toBeNull();
  await userEvent.keyboard('{Escape}');
  expect(document.activeElement).toBe(button('Open Notifications'));
  expect(host.update).not.toHaveBeenCalled();
});

it('focuses the composer when the last reminder is dismissed and the sidebar is hidden', async () => {
  const host = fixture([dueTask]);
  render(<App bridge={host.bridge}/>);
  await screen.findByText('1 scheduled task is due.');
  await userEvent.click(button('View'));
  await userEvent.click(screen.getByRole('menuitem', { name: 'Toggle Sidebar' }));
  await userEvent.click(button('Open Notifications'));
  await userEvent.click(button('Dismiss reminder for Read the figures'));
  await waitFor(() => expect(screen.queryByRole('list', { name: 'Due reminders' })).toBeNull());
  await userEvent.click(button('Close dialogue'));
  expect(screen.queryByRole('button', { name: 'Open Notifications' })).toBeNull();
  expect(document.activeElement).toBe(screen.getByLabelText('Message for Aster'));
});
