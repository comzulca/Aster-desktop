import { useEffect, useRef, useState } from 'react';
import type { Bridge } from './types';
import type { MailMessage, MailPage } from './mailbox';
import type { GmailIntent, GmailStatus } from './gmail';
import { gmailError, validGmailQuery, validGmailReply, validGmailStatus } from './gmail';
import { MailboxResults } from './MailboxResults';

export function Gmail({ bridge, locked, onClose }: { bridge: Bridge; locked: boolean; onClose: () => void }) {
  const load = bridge.getGmailStatus;
  const action = bridge.gmailAction;
  const [status, setStatus] = useState<GmailStatus | null>(null);
  const [query, setQuery] = useState('');
  const [page, setPage] = useState<MailPage | null>(null);
  const [message, setMessage] = useState<MailMessage | null>(null);
  const [feedback, setFeedback] = useState('');
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const revision = useRef(0);
  const currentAction = useRef<GmailIntent['kind'] | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => { heading.current?.focus(); }, []);

  function clearMail() {
    setPage(null);
    setMessage(null);
  }

  function applyStatus(value: GmailStatus) {
    setStatus(value);
    if (value.state !== 'connected') {
      clearMail();
      setQuery('');
    }
    if (value.state === 'signInFailed') {
      setFeedback(gmailError(value.reason));
      setFailed(true);
    }
  }

  useEffect(() => {
    if (!load || !action) return;
    const ticket = ++revision.current;
    void load().then(value => {
      if (ticket !== revision.current) return;
      if (!validGmailStatus(value)) throw new Error('gmail_status_invalid');
      applyStatus(value);
    }).catch(error => {
      if (ticket === revision.current) { setFeedback(gmailError(error)); setFailed(true); }
    });
    return () => { revision.current++; };
  }, [load, action]);

  const phase = status?.state;
  useEffect(() => {
    if (!load || !action || (phase !== 'awaitingBrowser' && phase !== 'connected')) return;
    let disposed = false;
    let checking = false;
    const timer = window.setInterval(() => {
      if (checking || currentAction.current !== null) return;
      checking = true;
      const ticket = revision.current;
      void load().then(value => {
        if (disposed || ticket !== revision.current) return;
        if (!validGmailStatus(value)) throw new Error('gmail_status_invalid');
        applyStatus(value);
        if (phase === 'awaitingBrowser' && value.state === 'connected') {
          setFeedback('Signed in to Gmail.');
          setFailed(false);
        } else if (phase === 'connected' && value.state === 'disconnected') {
          setFeedback('The Gmail session expired.');
          setFailed(false);
        }
      }).catch(error => {
        if (disposed || ticket !== revision.current) return;
        clearMail();
        if (phase === 'connected') setStatus(null);
        setFeedback(gmailError(error));
        setFailed(true);
      }).finally(() => { checking = false; });
    }, phase === 'awaitingBrowser' ? 1000 : 3000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [load, action, phase]);

  async function run(input: GmailIntent, closeAfter = false) {
    const ending = input.kind === 'disconnect';
    if (!action || currentAction.current === 'disconnect' || (!ending && (locked || currentAction.current !== null))) return;
    const ticket = ++revision.current;
    currentAction.current = input.kind;
    setBusy(true);
    setFeedback('');
    setFailed(false);
    if (ending || input.kind === 'inbox' || input.kind === 'search') clearMail();
    try {
      const value = await action(input);
      if (ticket !== revision.current) return;
      if (!validGmailReply(value, input)) throw new Error('gmail_response_invalid');
      switch (value.kind) {
        case 'status':
          applyStatus(value.status);
          if (ending) setFeedback(phase === 'awaitingBrowser' ? 'Sign-in cancelled.' : 'Disconnected from Gmail.');
          break;
        case 'messages':
          setPage(value);
          setFeedback(`${value.messages.length} ${value.messages.length === 1 ? 'message' : 'messages'} loaded.`);
          break;
        case 'message':
          setMessage(value.message);
          break;
      }
      if (closeAfter) onClose();
    } catch (error) {
      if (ticket !== revision.current) return;
      setFeedback(gmailError(error));
      setFailed(true);
      try {
        const latest = await load?.();
        if (ticket === revision.current && validGmailStatus(latest)) applyStatus(latest);
      } catch {
        // Keep the fixed operation error.
      }
    } finally {
      if (ticket === revision.current) { currentAction.current = null; setBusy(false); }
    }
  }

  const blocked = locked || busy;
  const invalid = query.trim() !== '' && !validGmailQuery(query);
  return <section className="mail-connector" aria-labelledby="gmail-heading">
    <header className="mail-connector-heading">
      <div>
        <h2 id="gmail-heading" ref={heading} tabIndex={-1}>Gmail</h2>
        <p>Read the mailbox you sign in to with Google.</p>
      </div>
      <button className="secondary-action" type="button" disabled={busy} onClick={() => {
        if (phase === 'awaitingBrowser') void run({ kind: 'disconnect' }, true);
        else onClose();
      }}>Close Gmail</button>
    </header>

    {(!load || !action) && <p role="status">Gmail requires the Aster Windows host.</p>}
    {load && action && !status && !feedback && <p role="status">Checking the local Gmail session…</p>}

    {(phase === 'disconnected' || phase === 'signInFailed') && <div className="mail-connector-form">
      <p>Select the OAuth client JSON from a Google Cloud Desktop app with the Gmail API enabled.</p>
      <div className="settings-actions">
        <button className="primary-action" type="button" disabled={blocked} onClick={() => void run({ kind: 'connect' })}>Connect Gmail</button>
      </div>
    </div>}

    {status?.state === 'awaitingBrowser' && <div className="mail-connector-form">
      <p role="status">Finish signing in to Google in your system browser.</p>
      <p>Sign-in expires in {status.expiresIn} seconds.</p>
      <div className="settings-actions">
        <button className="secondary-action" type="button" disabled={busy} onClick={() => void run({ kind: 'disconnect' })}>Cancel Gmail sign-in</button>
      </div>
    </div>}

    {phase === 'connected' && <>
      <div className="mail-connector-actions settings-actions">
        <button className="primary-action" type="button" disabled={blocked} onClick={() => void run({ kind: 'inbox' })}>Load inbox</button>
        <button className="secondary-action" type="button" onClick={() => void run({ kind: 'disconnect' })}>Disconnect Gmail</button>
      </div>
      <form className="mail-connector-form" onSubmit={event => {
        event.preventDefault();
        if (validGmailQuery(query)) void run({ kind: 'search', query: query.trim() });
      }}>
        <label htmlFor="gmail-search">Search Gmail</label>
        <div className="mail-connector-search">
          <input id="gmail-search" type="search" value={query} onChange={event => setQuery(event.target.value)}
            placeholder="from:team@example.com is:unread" maxLength={400} autoComplete="off"
            aria-invalid={invalid} aria-describedby={invalid ? 'gmail-search-help' : undefined} disabled={blocked}/>
          <button className="secondary-action" disabled={blocked || !validGmailQuery(query)}>Search mailbox</button>
        </div>
        {invalid && <p id="gmail-search-help">Use up to 200 characters on one line.</p>}
      </form>
      {page && <MailboxResults key={page.listId} provider="Gmail" page={page} message={message} disabled={blocked}
        onRead={(listId, index) => void run({ kind: 'read', listId, index })} onBack={() => setMessage(null)}/>}
    </>}

    {feedback && <p className="inline-state" role={failed ? 'alert' : 'status'}>{feedback}</p>}
  </section>;
}
