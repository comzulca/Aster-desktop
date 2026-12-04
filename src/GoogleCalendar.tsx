import { useEffect, useRef, useState } from 'react';
import type { Bridge } from './types';
import { CalendarTicket, calendarError, validCalendarIntent, validCalendarRange, validCalendarReply, validCalendarStatus } from './calendar-ui';
import type { CalendarData, CalendarIntent, CalendarMode, CalendarStatus } from './calendar-ui';

export function GoogleCalendar({ bridge, locked, onClose }: { bridge: Bridge; locked: boolean; onClose: (disconnectUnconfirmed?: boolean) => void }) {
  const load = bridge.getCalendarStatus;
  const action = bridge.calendarAction;
  const [status, setStatus] = useState<CalendarStatus | null>(null);
  const [data, setData] = useState<CalendarData | null>(null);
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [feedback, setFeedback] = useState('');
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [mode, setMode] = useState<CalendarMode>('agenda');
  const ticket = useRef(new CalendarTicket());
  const operation = useRef<CalendarIntent['kind'] | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, []);
  useEffect(() => {
    if (!load || !action) return;
    const rev = ticket.current.next();
    void load().then(value => {
      if (!ticket.current.current(rev)) return;
      if (!validCalendarStatus(value)) throw new Error('calendar_status_invalid');
      setStatus(value);
    }).catch(error => { if (ticket.current.current(rev)) { setStatus(null); setData(null); setFeedback(calendarError(error)); setFailed(true); } });
    return () => { ticket.current.next(); };
  }, [load, action]);
  // This polls only the local host's in-memory state; it never calls Google.
  const phase = status?.state;
  useEffect(() => {
    if (!load || (phase !== 'connected' && phase !== 'connecting')) return;
    let disposed = false, pending = false;
    const timer = window.setInterval(() => {
      if (pending || operation.current !== null) return;
      pending = true;
      const rev = ticket.current.next();
      void load().then(value => {
        if (disposed || !ticket.current.current(rev)) return;
        if (!validCalendarStatus(value)) throw new Error('calendar_status_invalid');
        setStatus(value);
        if (value.state !== 'connected') setData(null);
      }).catch(error => { if (!disposed && ticket.current.current(rev)) { setStatus(null); setData(null); setFeedback(calendarError(error)); setFailed(true); } }).finally(() => { pending = false; });
    }, 2000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [load, phase]);

  async function run(intent: CalendarIntent, closeAfter = false) {
    const disconnecting = intent.kind === 'disconnect';
    if (!action || !validCalendarIntent(intent) || operation.current === 'disconnect' || (!disconnecting && (locked || operation.current !== null))) return;
    const activeMode = status?.state === 'connected' ? status.mode : undefined;
    if (intent.kind === 'query' && !activeMode) return;
    const rev = ticket.current.next();
    operation.current = intent.kind;
    setBusy(true); setData(null); setFeedback(''); setFailed(false);
    if (disconnecting) { setFrom(''); setTo(''); }
    try {
      const reply: unknown = await action(intent);
      if (!ticket.current.current(rev)) return;
      if (!validCalendarReply(reply, intent, activeMode)) throw new Error('calendar_reply_invalid');
      if (reply.kind === 'status') {
        setStatus(reply.status);
        if (disconnecting) setFeedback('Disconnected locally. To revoke Google authorisation, use your Google Account settings.');
      } else setData(reply);
      if (closeAfter) onClose();
    } catch (error) {
      if (!ticket.current.current(rev)) return;
      // Closing the view is local. Only a valid host reply confirms disconnection.
      if (closeAfter) { onClose(true); return; }
      setData(null); setStatus(null); setFeedback(calendarError(error)); setFailed(true);
      try {
        const latest = await load?.();
        if (ticket.current.current(rev) && validCalendarStatus(latest)) setStatus(latest);
      } catch { /* No unverified connected state. */ }
    } finally {
      if (ticket.current.current(rev)) { operation.current = null; setBusy(false); }
    }
  }
  const ready = status?.state === 'connected';
  const connectedMode = ready ? status.mode : undefined;
  const disabled = locked || busy;
  return <section className="drive-panel" aria-labelledby="google-calendar-heading" aria-busy={busy}>
    <header className="drive-heading"><div><h2 id="google-calendar-heading" ref={heading} tabIndex={-1}>Google Calendar</h2><p>Read the primary calendar or its busy intervals. No changes, invitations or AI disclosure.</p></div>
      <button type="button" className="secondary-action" disabled={operation.current === 'disconnect'} onClick={() => { if (action) void run({ kind: 'disconnect' }, true); else onClose(); }}>Close Google Calendar</button>
    </header>
    {(!load || !action || phase === 'unavailable') && <p role="status">This connector is disabled in the default build.</p>}
    {load && action && !status && !feedback && !busy && <p role="status">Checking the local Google Calendar session…</p>}
    {phase === 'disconnected' && !busy && <div className="drive-connect"><p>Select the OAuth JSON from a Google Cloud Desktop app with Calendar API enabled. Authorise the account in your browser. Aster does not independently display its email address.</p>
      <label htmlFor="calendar-mode">Read-only access</label><select id="calendar-mode" disabled={disabled} value={mode} onChange={e => { if (e.target.value === 'agenda' || e.target.value === 'availability') setMode(e.target.value); }}><option value="agenda">Agenda (event titles and dates)</option><option value="availability">Availability (busy intervals only)</option></select>
      <button type="button" className="primary-action" disabled={disabled} onClick={() => void run({ kind: 'connect', mode })}>Connect Google Calendar</button></div>}
    {(busy && operation.current === 'connect' || phase === 'connecting') && <div className="drive-connect"><p role="status">Complete the Windows review and Google browser sign-in.</p><button className="secondary-action" type="button" disabled={operation.current === 'disconnect'} onClick={() => void run({ kind: 'disconnect' })}>Cancel Calendar sign-in</button></div>}
    {ready && <><p className="drive-account">Connected to the selected Google account · {connectedMode === 'agenda' ? 'Agenda' : 'Availability'} · read-only</p><button type="button" className="secondary-action" disabled={operation.current === 'disconnect'} onClick={() => void run({ kind: 'disconnect' })}>Disconnect Google Calendar</button>
      <form className="drive-search" onSubmit={event => { event.preventDefault(); if (validCalendarRange(from, to)) void run({ kind: 'query', from, to }); }}>
        <p id="calendar-range-help">UTC dates, one to 31 days. The end date is exclusive. All-day events retain their calendar dates; they are not UTC timestamps.</p>
        <label htmlFor="calendar-from">From date (inclusive)</label><input id="calendar-from" aria-describedby="calendar-range-help" type="date" min="1900-01-01" max="2199-12-31" value={from} disabled={disabled} onChange={e => { setFrom(e.target.value); setData(null); }}/>
        <label htmlFor="calendar-to">To date (exclusive)</label><input id="calendar-to" aria-describedby="calendar-range-help" type="date" min="1900-01-01" max="2199-12-31" value={to} disabled={disabled} onChange={e => { setTo(e.target.value); setData(null); }}/>
        <button className="primary-action" disabled={disabled || !validCalendarRange(from, to)}>Review query in Windows</button>
      </form>
      {data?.kind === 'agenda' && <section className="drive-listing" aria-label="Calendar agenda"><h3>Agenda</h3>{data.agenda.incomplete && <p role="status">Partial results. Select a shorter interval; further pages were not fetched.</p>}{data.agenda.events.length ? <ul>{data.agenda.events.map((event, i) => <li key={i}><div className="drive-file-details"><strong dir="auto">{event.title}</strong><span>{event.allDay ? 'All day: ' : ''}{event.start} → {event.end}{event.allDay ? ' (end exclusive)' : ''}{event.tentative ? ' · Tentative' : ''}</span></div></li>)}</ul> : <p>{data.agenda.incomplete ? 'No events on this partial page.' : 'No events returned in this interval.'}</p>}</section>}
      {data?.kind === 'availability' && <section className="drive-listing" aria-label="Calendar busy intervals"><h3>Busy intervals</h3>{data.busy.length ? <ul>{data.busy.map((slot, i) => <li key={i}><span>{slot.start} → {slot.end}</span></li>)}</ul> : <p>Google returned no busy intervals for this primary calendar and range. Other calendars were not checked.</p>}</section>}
    </>}
    {feedback && <p className="inline-state" role={failed ? 'alert' : 'status'}>{feedback}</p>}
  </section>;
}
