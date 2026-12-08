import { useEffect, useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import type { Bridge } from './types';
import {
  confirmsScheduleUpdate, formatUtcMinute, parseUtcMinute, sameTask, utcInput, validSchedulePlan, validScheduleSnapshot,
  type ScheduleAction, type ScheduleRepeat, type ScheduleSnapshot, type ScheduledTask,
} from './schedule-tasks';

const POLL_MS = 5000;
const statuses: Record<string, string> = {
  private_store_conflict: 'The schedule changed. Review the refreshed list before trying again.',
  private_store_denied: 'Aster could not accept that change. Check the task and its UTC start time.',
  private_store_capacity: 'The scheduled task store is at capacity.',
};

export function useScheduleTasks(bridge: Bridge, ready: boolean) {
  const [snapshot, setSnapshot] = useState<ScheduleSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState('');
  const scope = useRef<{ active: boolean; writing: boolean; generation: number } | null>(null);
  const refresh = useRef<(afterConflict?: boolean) => void>(() => {});
  useEffect(() => {
    setSnapshot(null);
    setSaving(false);
    setNotice('');
    setLoading(false);
    if (!ready || !bridge.getScheduledTasks || !bridge.updateScheduledTasks) return;
    const session = { active: true, writing: false, generation: 0 };
    scope.current = session;
    let reading = false;
    let refreshPending = false;
    async function read(afterConflict = false) {
      if (!session.active || session.writing) return;
      if (reading) {
        if (afterConflict) refreshPending = true;
        return;
      }
      refreshPending = false;
      const version = session.generation;
      reading = true;
      try {
        const candidate: unknown = await bridge.getScheduledTasks!();
        if (!validScheduleSnapshot(candidate)) throw new Error('invalid_schedule_snapshot');
        if (session.active && version === session.generation) {
          setSnapshot(current => current && current.revision > candidate.revision ? current : candidate);
        }
      } catch {
        if (session.active && version === session.generation) setSnapshot(null);
      } finally {
        reading = false;
        if (session.active) {
          setLoading(false);
          if (refreshPending) void read(true);
        }
      }
    }
    refresh.current = afterConflict => { void read(afterConflict); };
    setLoading(true);
    refresh.current();
    const timer = window.setInterval(refresh.current, POLL_MS);
    const onFocus = () => refresh.current();
    window.addEventListener('focus', onFocus);
    return () => {
      session.active = false;
      scope.current = null;
      refresh.current = () => {};
      window.clearInterval(timer);
      window.removeEventListener('focus', onFocus);
    };
  }, [bridge, ready]);

  async function update(action: ScheduleAction, expectedRevision: number) {
    const session = scope.current;
    if (!session?.active || session.writing || !bridge.updateScheduledTasks || snapshot?.revision !== expectedRevision) return false;
    session.writing = true;
    session.generation++;
    setSaving(true);
    setNotice('');
    let refreshAfter = false;
    try {
      const receipt: unknown = await bridge.updateScheduledTasks({ expectedRevision, action });
      if (!validScheduleSnapshot(receipt) || !confirmsScheduleUpdate(snapshot, receipt, action)) throw new Error('invalid_schedule_receipt');
      if (!session.active) return false;
      setSnapshot(receipt);
      return true;
    } catch (error) {
      if (session.active) {
        setNotice(typeof error === 'string' && Object.hasOwn(statuses, error) ? statuses[error] : 'Aster could not verify the schedule change. Review the local list before trying again.');
        refreshAfter = true;
      }
      return false;
    } finally {
      session.writing = false;
      if (session.active) {
        setSaving(false);
        if (refreshAfter) refresh.current(true);
      }
    }
  }
  return { snapshot, loading, saving, notice, update, reload: () => refresh.current() };
}

type Editor = { original: ScheduledTask | null; revision: number; title: string; details: string; at: string; repeat: ScheduleRepeat };
type Removal = { id: string; revision: number };
type Props = ReturnType<typeof useScheduleTasks> & {
  disabled: boolean;
  canPrepareDraft: boolean;
  onPrepareDraft(text: string): void;
};

const repeatLabels: Record<ScheduleRepeat, string> = { once: 'Once', daily: 'Daily', weekly: 'Weekly' };

export function ScheduleTasks({ snapshot, loading, saving, notice, update, reload, disabled, canPrepareDraft, onPrepareDraft }: Props) {
  const [editor, setEditor] = useState<Editor | null>(null);
  const [removal, setRemoval] = useState<Removal | null>(null);
  const [error, setError] = useState('');
  const titleInput = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLButtonElement | null>(null);
  const removalOpener = useRef<HTMLButtonElement | null>(null);
  const keepTaskButton = useRef<HTMLButtonElement>(null);
  const newTaskButton = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const editorOpen = editor !== null;
  const tasks = snapshot?.tasks ?? [];
  const removalOpen = removal !== null && tasks.some(task => task.id === removal.id);
  const due = tasks.filter(task => task.unreadAt !== null).sort((left, right) => right.unreadAt! - left.unreadAt!);
  const unavailable = disabled || saving || !snapshot;
  const changeDisabled = unavailable || editorOpen || removalOpen;

  useLayoutEffect(() => {
    if (editorOpen) {
      titleInput.current?.focus();
      return;
    }
    const previous = opener.current;
    opener.current = null;
    if (previous?.isConnected && !previous.disabled) previous.focus();
  }, [editorOpen]);

  useLayoutEffect(() => {
    if (removalOpen) {
      keepTaskButton.current?.focus();
      return;
    }
    if (removal) setRemoval(null);
    const previous = removalOpener.current;
    removalOpener.current = null;
    if (!previous || previous.ownerDocument.activeElement !== previous.ownerDocument.body) return;
    [previous, newTaskButton.current, heading.current].find(target => target?.isConnected
      && !target.closest('[hidden], [inert], [aria-hidden="true"]')
      && !target.matches(':disabled'))?.focus();
  }, [removal, removalOpen]);

  function openEditor(trigger: HTMLButtonElement, task?: ScheduledTask) {
    if (changeDisabled || !snapshot) return;
    opener.current = trigger;
    setError('');
    setEditor({
      original: task ?? null, revision: snapshot.revision, title: task?.plan.title ?? '', details: task?.plan.details ?? '',
      at: task?.nextAt && task.nextAt > Date.now() / 1000 ? utcInput(task.nextAt) : '',
      repeat: task?.plan.repeat ?? 'once',
    });
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (unavailable || !editor || !snapshot) return;
    const startsAt = parseUtcMinute(editor.at);
    const plan = { title: editor.title.trim(), details: editor.details, startsAt, repeat: editor.repeat };
    if (!validSchedulePlan(plan) || plan.startsAt <= Date.now() / 1000) {
      setError('Enter a title, optional details and a future date and time in UTC.');
      return;
    }
    if (editor.revision !== snapshot.revision) {
      if (editor.original) {
        const refreshed = snapshot.tasks.find(task => task.id === editor.original?.id);
        if (!refreshed || !sameTask(editor.original, refreshed)) {
          setError('This task changed in another operation. Cancel and reopen it before editing; nothing was saved.');
          return;
        }
      }
      setError('The schedule changed. Review the list and select Save again to use the refreshed revision.');
      setEditor({ ...editor, revision: snapshot.revision });
      return;
    }
    setError('');
    const action: ScheduleAction = editor.original ? { kind: 'edit', id: editor.original.id, plan } : { kind: 'create', plan };
    if (await update(action, editor.revision)) setEditor(null);
  }

  return <section className="settings-section schedule-tasks" aria-labelledby="scheduled-tasks-heading">
    <h3 id="scheduled-tasks-heading" ref={heading} tabIndex={-1}>Scheduled Tasks</h3>
    <p>Set local reminders for Aster. After closing or sleeping, Aster shows the latest missed reminder for each active task when it next runs.</p>
    {loading && <p role="status">Loading scheduled tasks…</p>}
    {saving && <p role="status">Saving the schedule…</p>}
    {!snapshot && !loading && <p role="status">The local schedule is unavailable. <button type="button" className="availability-action" onClick={reload}>Refresh</button></p>}
    {notice && <p className="inline-state" role="alert">{notice}</p>}
    {due.length > 0 && <div>
      <h4>Due reminders</h4>
      <ul aria-label="Due reminders" className="schedule-list">
        {due.map(task => <li key={task.id}>
          <strong>{task.plan.title}</strong>
          <p>Due {formatUtcMinute(task.unreadAt!)}</p>
          {task.plan.details && <p className="schedule-details">{task.plan.details}</p>}
          <div className="settings-actions">
            <button type="button" className="secondary-action" disabled={changeDisabled || !canPrepareDraft} aria-label={'Prepare chat draft for ' + task.plan.title}
              onClick={() => onPrepareDraft(task.plan.details.trim() ? task.plan.details : task.plan.title)}>Prepare chat draft</button>
            <button type="button" className="secondary-action" disabled={changeDisabled} aria-label={'Dismiss reminder for ' + task.plan.title}
              onClick={() => { if (snapshot) void update({ kind: 'dismiss', id: task.id, dueAt: task.unreadAt! }, snapshot.revision); }}>Dismiss reminder</button>
          </div>
        </li>)}
      </ul>
      {!canPrepareDraft && <p>Prepare a task from an empty chat without attachments after finishing any open Settings edits.</p>}
    </div>}
    <div className="settings-actions">
      <button type="button" className="primary-action" ref={newTaskButton} disabled={changeDisabled || tasks.length >= 32} onClick={event => openEditor(event.currentTarget)}>New scheduled task</button>
    </div>
    {tasks.length >= 32 && <p>The list is full. Remove a task to add another.</p>}
    {editor && <form className="schedule-editor package-editor" aria-label={editor.original ? 'Edit scheduled task' : 'New scheduled task'} onSubmit={event => void save(event)}>
      <label>Task title<input ref={titleInput} required maxLength={160} value={editor.title} disabled={unavailable} onChange={event => setEditor({ ...editor, title: event.target.value })}/></label>
      <label>Task details (optional)<textarea rows={3} maxLength={4000} value={editor.details} disabled={unavailable} onChange={event => setEditor({ ...editor, details: event.target.value })}/></label>
      <div className="schedule-fields">
        <label>First date and time (UTC)<input type="datetime-local" required min="2000-01-01T00:00" max="9999-12-31T23:59" value={editor.at} disabled={unavailable} onChange={event => setEditor({ ...editor, at: event.target.value })}/></label>
        <div>
          <label htmlFor="scheduled-task-repeat">Repeat</label>
          <select id="scheduled-task-repeat" value={editor.repeat} disabled={unavailable} onChange={event => setEditor({ ...editor, repeat: event.target.value as ScheduleRepeat })}>
            {Object.entries(repeatLabels).map(([level, label]) => <option key={level} value={level}>{label}</option>)}
          </select>
        </div>
      </div>
      <p>Repeats keep the same UTC time across daylight-saving changes. {editor.original && 'Saving replaces the previous schedule and clears its due reminder.'}</p>
      {error && <p role="alert" className="inline-state">{error}</p>}
      <div className="settings-actions">
        <button type="button" className="secondary-action" disabled={saving} onClick={() => { setError(''); setEditor(null); }}>Cancel task editor</button>
        <button type="submit" className="primary-action" disabled={unavailable}>Save scheduled task</button>
      </div>
    </form>}
    {snapshot && (tasks.length ? <ul aria-label="Scheduled tasks" className="schedule-list">
      {tasks.map(task => <li key={task.id}>
        <strong>{task.plan.title}</strong>
        <p>{repeatLabels[task.plan.repeat]} · {task.paused ? 'Paused' : task.nextAt === null ? 'Completed' : 'Next ' + formatUtcMinute(task.nextAt)}</p>
        <div className="settings-actions">
          <button type="button" className="secondary-action" disabled={changeDisabled} aria-label={'Edit task ' + task.plan.title} onClick={event => openEditor(event.currentTarget, task)}>Edit</button>
          {task.nextAt !== null && <button type="button" className="secondary-action" disabled={changeDisabled}
            aria-label={(task.paused ? 'Resume task ' : 'Pause task ') + task.plan.title}
            onClick={() => void update({ kind: 'setPaused', id: task.id, paused: !task.paused }, snapshot.revision)}>{task.paused ? 'Resume' : 'Pause'}</button>}
          <button type="button" className="secondary-action" disabled={changeDisabled} aria-label={'Remove task ' + task.plan.title}
            onClick={event => {
              removalOpener.current = event.currentTarget;
              setRemoval({ id: task.id, revision: snapshot.revision });
            }}>Remove</button>
        </div>
        {removal?.id === task.id && <div role="group" aria-label={'Confirm removal of ' + task.plan.title}>
          <p>Remove this task and its due reminder from the list?</p>
          {removal.revision !== snapshot.revision && <p role="status">The schedule changed. Keep the task and open its removal confirmation again.</p>}
          <div className="settings-actions">
            <button type="button" className="secondary-action" ref={keepTaskButton} disabled={saving} onClick={() => setRemoval(null)}>Keep task</button>
            <button type="button" className="primary-action" disabled={unavailable || removal.revision !== snapshot.revision}
              onClick={async () => {
                await update({ kind: 'remove', id: task.id }, removal.revision);
                setRemoval(current => current === removal ? null : current);
              }}>Confirm removal</button>
          </div>
        </div>}
      </li>)}
    </ul> : <p>No tasks scheduled.</p>)}
  </section>;
}
