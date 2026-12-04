import { useEffect, useRef, useState } from 'react';
import type { Bridge } from './types';
import { outlookError, validClientId, validOutlookReply, validOutlookStatus, validSearch } from './outlook-email';
import type { OutlookIntent, OutlookMessage, OutlookReply, OutlookStatus } from './outlook-email';

type Page = Extract<OutlookReply, { kind: 'messages' }>;
const disconnected: OutlookStatus = { state: 'disconnected' };

export function OutlookEmail({ bridge, locked, onClose }: { bridge: Bridge; locked: boolean; onClose: () => void }) {
  const load = bridge.getOutlookEmailStatus;
  const action = bridge.outlookEmailAction;
  const available = Boolean(load && action);
  const [status, setStatus] = useState<OutlookStatus | null>(null);
  const [clientId, setClientId] = useState('');
  const [query, setQuery] = useState('');
  const [page, setPage] = useState<Page | null>(null);
  const [message, setMessage] = useState<OutlookMessage | null>(null);
  const [feedback, setFeedback] = useState('');
  const [failed, setFailed] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [busy, setBusy] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const running = useRef(false);
  const request = useRef(0);
  const readOpener = useRef<HTMLButtonElement | null>(null);
  const messageBack = useRef<HTMLButtonElement>(null);

  useEffect(() => { heading.current?.focus(); }, []);
  useEffect(() => { if (message) messageBack.current?.focus(); }, [message]);
  useEffect(() => {
    if (!available || !load) return;
    const ticket = ++request.current;
    void load().then(receipt => {
      if (ticket !== request.current) return;
      if (!validOutlookStatus(receipt)) throw new Error('outlook_status_invalid');
      setStatus(receipt);
    }).catch(error => {
      if (ticket === request.current) { setFeedback(outlookError(error)); setFailed(true); }
    });
    return () => { request.current++; };
  }, [available, load]);

  useEffect(() => {
    if (!status || status.state === 'disconnected') return;
    const started = performance.now();
    const timer = window.setInterval(() => {
      const seconds = Math.floor((performance.now() - started) / 1000);
      setElapsed(seconds);
      if (seconds >= status.expiresIn) {
        window.clearInterval(timer);
        request.current++;
        running.current = false;
        setBusy(false);
        setStatus(disconnected);
        clearMail();
        setQuery('');
        setFeedback(status.state === 'connected' ? 'The Outlook session expired.' : 'The Microsoft sign-in code expired.');
        setFailed(false);
      }
    }, 1000);
    return () => window.clearInterval(timer);
  }, [status]);

  function clearMail() {
    readOpener.current = null;
    setPage(null);
    setMessage(null);
  }

  function applyStatus(value: OutlookStatus) {
    setElapsed(0);
    setStatus(value);
    if (value.state !== 'connected') {
      clearMail();
      if (value.state === 'disconnected') setQuery('');
    }
  }

  async function run(input: OutlookIntent) {
    const ending = input.kind === 'disconnect';
    if (!action || (locked || running.current) && !ending) return;
    const ticket = ++request.current;
    running.current = true;
    setBusy(true);
    setFeedback('');
    setFailed(false);
    if (ending || input.kind === 'inbox' || input.kind === 'search') {
      clearMail();
    }
    try {
      const receipt = await action(input);
      if (ticket !== request.current) return;
      if (!validOutlookReply(receipt, input)) throw new Error('outlook_response_invalid');
      switch (receipt.kind) {
        case 'status':
          applyStatus(receipt.status);
          if (receipt.status.state === 'connected') {
            setClientId('');
            setFeedback('Signed in to Outlook.');
          } else if (input.kind === 'checkSignIn' && receipt.status.state === 'awaitingSignIn') {
            setFeedback('Sign-in is pending. Finish at Microsoft, then check again.');
          } else if (ending) {
            setFeedback('Disconnected from Outlook.');
          }
          break;
        case 'messages':
          setPage(receipt);
          setFeedback(`${receipt.messages.length} ${receipt.messages.length === 1 ? 'message' : 'messages'} loaded.`);
          break;
        case 'message':
          setMessage(receipt.message);
          break;
      }
    } catch (error) {
      if (ticket !== request.current) return;
      setFeedback(outlookError(error));
      setFailed(true);
      try {
        const recovered = await load?.();
        if (ticket === request.current && validOutlookStatus(recovered)) applyStatus(recovered);
      } catch {
        // The original fixed error stays visible.
      }
    } finally {
      if (ticket === request.current) { running.current = false; setBusy(false); }
    }
  }

  const blocked = locked || busy;
  const invalidSearch = Boolean(query.trim()) && !validSearch(query);
  return <section className="outlook-email" aria-labelledby="outlook-email-heading">
    <header className="outlook-heading">
      <div>
        <h2 id="outlook-email-heading" ref={heading} tabIndex={-1}>Outlook_Email</h2>
        <p>Read the Outlook mailbox you sign in to with Microsoft.</p>
      </div>
      <button className="secondary-action" type="button" disabled={busy} onClick={onClose}>Close Outlook_Email</button>
    </header>

    {!available && <p role="status">Outlook_Email requires the Aster Windows host.</p>}
    {available && !status && !feedback && <p role="status">Checking the local Outlook session…</p>}

    {status?.state === 'disconnected' && <form className="outlook-form" onSubmit={event => {
      event.preventDefault();
      if (validClientId(clientId.trim())) void run({ kind: 'connect', clientId: clientId.trim() });
    }}>
      <label htmlFor="outlook-client-id">Microsoft Entra application (client) ID</label>
      <p id="outlook-registration">Use a public client registration with delegated Microsoft Graph Mail.Read.</p>
      <input id="outlook-client-id" aria-describedby="outlook-registration" type="text" value={clientId}
        onChange={event => setClientId(event.target.value)} autoComplete="off" spellCheck={false}
        placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" maxLength={36} disabled={blocked}/>
      <div className="settings-actions">
        <button className="primary-action" disabled={blocked || !validClientId(clientId.trim())}>Connect Outlook</button>
      </div>
    </form>}

    {status?.state === 'awaitingSignIn' && <div className="outlook-sign-in">
      <p>Open <kbd>{status.verificationUri}</kbd> in your browser and enter this code.</p>
      <p className="outlook-code"><code>{status.userCode}</code></p>
      <p>Code expires in {Math.max(0, status.expiresIn - elapsed)} seconds.</p>
      <div className="settings-actions">
        <button className="primary-action" type="button" disabled={blocked || elapsed < status.checkIn}
          onClick={() => void run({ kind: 'checkSignIn' })}>Check sign-in</button>
        <button className="secondary-action" type="button" onClick={() => void run({ kind: 'disconnect' })}>Cancel sign-in</button>
      </div>
    </div>}

    {status?.state === 'connected' && <>
      <div className="outlook-mailbox-actions settings-actions">
        <button className="primary-action" type="button" disabled={blocked} onClick={() => void run({ kind: 'inbox' })}>Load inbox</button>
        <button className="secondary-action" type="button" onClick={() => void run({ kind: 'disconnect' })}>Disconnect Outlook</button>
      </div>
      <form className="outlook-form" onSubmit={event => {
        event.preventDefault();
        if (validSearch(query)) void run({ kind: 'search', query: query.trim() });
      }}>
        <label htmlFor="outlook-search">Search Outlook</label>
        <div className="outlook-search">
          <input id="outlook-search" type="search" value={query} onChange={event => setQuery(event.target.value)}
            maxLength={240} autoComplete="off" disabled={blocked} aria-invalid={invalidSearch}
            aria-describedby={invalidSearch ? 'outlook-search-help' : undefined}/>
          <button className="secondary-action" disabled={blocked || !validSearch(query)}>Search mailbox</button>
        </div>
        {invalidSearch && <p id="outlook-search-help">Use up to 120 characters without quotes, backslashes or colons.</p>}
      </form>
      {page && <div className="outlook-results" hidden={Boolean(message)}>
        <h3>Messages</h3>
        {page.moreAvailable && <p>Showing the first page. Search for a narrower phrase to find more specific messages.</p>}
        {page.messages.length === 0 ? <p>No messages found.</p> :
          <ul aria-label="Outlook messages">{page.messages.map((mail, index) => <li key={index}>
            <button className="outlook-result" type="button" disabled={blocked}
              onClick={event => {
                readOpener.current = event.currentTarget;
                void run({ kind: 'read', listId: page.listId, index });
              }}>
              <strong>{mail.subject || '(No subject)'}</strong>
              <span>{[mail.sender, mail.receivedAt].filter(Boolean).join(' · ')}</span>
              {mail.preview && <span>{mail.preview}</span>}
            </button>
          </li>)}</ul>}
      </div>}
      {message && <article className="outlook-message" aria-label="Outlook message">
        <button ref={messageBack} className="secondary-action" type="button" onClick={() => {
          setMessage(null);
          requestAnimationFrame(() => readOpener.current?.focus());
        }}>Back to results</button>
        <h3>{message.subject || '(No subject)'}</h3>
        <p>{[message.sender, message.receivedAt].filter(Boolean).join(' · ')}</p>
        <pre>{message.body || '(Empty message)'}</pre>
        {message.truncated && <p>Only the first 32,000 characters are shown.</p>}
      </article>}
    </>}

    {feedback && <p className="inline-state" role={failed ? 'alert' : 'status'}>{feedback}</p>}
  </section>;
}
