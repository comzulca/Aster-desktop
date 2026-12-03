import { useEffect, useRef, useState } from 'react';
import { driveError, driveFileDetails, validDriveQuery, validDriveReply, validDriveStatus } from './google-drive';
import type { DriveIntent, DriveListing, DrivePreview, DriveStatus } from './google-drive';
import type { Bridge } from './types';

export function GoogleDrive({ bridge, locked, onClose }: { bridge: Bridge; locked: boolean; onClose: () => void }) {
  const load = bridge.getDriveStatus;
  const action = bridge.driveAction;
  const [status, setStatus] = useState<DriveStatus | null>(null);
  const [listing, setListing] = useState<DriveListing | null>(null);
  const [preview, setPreview] = useState<DrivePreview | null>(null);
  const [query, setQuery] = useState('');
  const [feedback, setFeedback] = useState('');
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const ticket = useRef(0);
  const operation = useRef<DriveIntent['kind'] | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const listHeading = useRef<HTMLHeadingElement>(null);
  const back = useRef<HTMLButtonElement>(null);
  const opener = useRef<HTMLButtonElement | null>(null);

  useEffect(() => { heading.current?.focus(); }, []);
  useEffect(() => { if (listing) listHeading.current?.focus(); }, [listing]);
  useEffect(() => { if (preview) back.current?.focus(); }, [preview]);

  function clearResults() {
    setListing(null);
    setPreview(null);
    setQuery('');
    opener.current = null;
  }

  function acceptStatus(next: DriveStatus) {
    setStatus(next);
    if (next.state !== 'connected') clearResults();
    if (next.state === 'signInFailed') {
      setFailed(true);
      setFeedback(driveError(next.reason));
    }
  }

  useEffect(() => {
    if (!load || !action) return;
    const revision = ++ticket.current;
    void load().then(receipt => {
      if (ticket.current !== revision) return;
      if (!validDriveStatus(receipt)) throw new Error('drive_status_invalid');
      acceptStatus(receipt);
    }).catch(error => {
      if (revision === ticket.current) { setFeedback(driveError(error)); setFailed(true); }
    });
    return () => { ticket.current++; };
  }, [load, action]);

  const phase = status?.state;
  useEffect(() => {
    if (!load || !action || (phase !== 'awaitingBrowser' && phase !== 'connected')) return;
    let disposed = false;
    let checking = false;
    const timer = window.setInterval(() => {
      if (checking || operation.current !== null) return;
      const revision = ticket.current;
      checking = true;
      void load().then(next => {
        if (disposed || revision !== ticket.current) return;
        if (!validDriveStatus(next)) throw new Error('drive_status_invalid');
        acceptStatus(next);
        if (phase === 'awaitingBrowser' && next.state === 'connected') {
          setFeedback('Connected to Google Drive.');
          setFailed(false);
        } else if (phase === 'connected' && next.state === 'disconnected') {
          setFeedback('The Google Drive session expired.');
          setFailed(false);
        }
      }).catch(error => {
        if (disposed || revision !== ticket.current) return;
        if (phase === 'connected') { clearResults(); setStatus(null); }
        setFeedback(driveError(error));
        setFailed(true);
      }).finally(() => { checking = false; });
    }, phase === 'awaitingBrowser' ? 1000 : 3000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [load, action, phase]);

  async function run(intent: DriveIntent, closeAfter = false) {
    const disconnecting = intent.kind === 'disconnect';
    if (!action || operation.current === 'disconnect' || (!disconnecting && (locked || operation.current !== null))) return;
    const revision = ++ticket.current;
    operation.current = intent.kind;
    setBusy(true);
    setFeedback('');
    setFailed(false);
    if (disconnecting) clearResults();
    try {
      const reply = await action(intent);
      if (revision !== ticket.current) return;
      if (!validDriveReply(reply, intent)) throw new Error('drive_response_invalid');
      switch (reply.kind) {
        case 'status':
          acceptStatus(reply.status);
          if (disconnecting) setFeedback(phase === 'awaitingBrowser' ? 'Sign-in cancelled.' : 'Disconnected from Google Drive.');
          break;
        case 'listing':
          setListing(reply.listing);
          setPreview(null);
          opener.current = null;
          break;
        case 'preview':
          setPreview(reply.preview);
          break;
      }
      if (closeAfter) onClose();
    } catch (error) {
      if (revision !== ticket.current) return;
      setFeedback(driveError(error));
      setFailed(true);
      try {
        const latest = await load?.();
        if (revision === ticket.current && validDriveStatus(latest)) acceptStatus(latest);
      } catch {
        // Keep the original, fixed error.
      }
    } finally {
      if (revision === ticket.current) { operation.current = null; setBusy(false); }
    }
  }

  const blocked = locked || busy;
  const invalidQuery = Boolean(query.trim()) && !validDriveQuery(query);

  return <section className="drive-panel" aria-labelledby="google-drive-heading" aria-busy={busy}>
    <header className="drive-heading">
      <div>
        <h2 id="google-drive-heading" ref={heading} tabIndex={-1}>Google Drive</h2>
        <p>Browse files and review text previews in the signed-in account.</p>
      </div>
      <button className="secondary-action" type="button" disabled={busy} onClick={() => {
        if (phase === 'awaitingBrowser') void run({ kind: 'disconnect' }, true);
        else onClose();
      }}>Close Google Drive</button>
    </header>

    {(!load || !action) && <p role="status">Google Drive requires the Aster Windows host.</p>}
    {load && action && !status && !feedback && <p role="status">Checking the local Google Drive session…</p>}
    {(phase === 'disconnected' || phase === 'signInFailed') && <div className="drive-connect">
      <p>Select the OAuth client JSON from a Google Cloud Desktop app with the Drive API enabled.</p>
      <button className="primary-action" type="button" disabled={blocked} onClick={() => void run({ kind: 'connect' })}>Connect Google Drive</button>
    </div>}
    {status?.state === 'awaitingBrowser' && <div className="drive-connect">
      <p role="status">Finish signing in to Google in your system browser.</p>
      <p>Sign-in expires in {status.expiresIn} seconds.</p>
      <button className="secondary-action" type="button" disabled={busy} onClick={() => void run({ kind: 'disconnect' })}>Cancel Drive sign-in</button>
    </div>}

    {status?.state === 'connected' && <>
      <p className="drive-account">Signed in as <strong>{status.account}</strong></p>
      <div className="settings-actions drive-actions">
        <button className="primary-action" type="button" disabled={blocked} onClick={() => void run({ kind: 'myDrive' })}>Open My Drive</button>
        <button className="secondary-action" type="button" disabled={operation.current === 'disconnect'} onClick={() => void run({ kind: 'disconnect' })}>Disconnect Google Drive</button>
      </div>
      <form className="drive-search" onSubmit={event => {
        event.preventDefault();
        if (validDriveQuery(query)) void run({ kind: 'search', query: query.trim() });
      }}>
        <label htmlFor="drive-query">Filename prefix</label>
        <div className="settings-actions drive-actions">
          <input id="drive-query" type="search" value={query} disabled={blocked} maxLength={320} autoComplete="off"
            onChange={event => setQuery(event.target.value)} aria-invalid={invalidQuery}
            aria-describedby={invalidQuery ? 'drive-query-help' : undefined}/>
          <button className="secondary-action" disabled={blocked || !validDriveQuery(query)}>Search Drive</button>
        </div>
        {invalidQuery && <p id="drive-query-help">Enter one line of up to 160 characters.</p>}
      </form>
      {listing && <section className="drive-listing" hidden={Boolean(preview)} aria-labelledby="drive-listing-heading">
        <h3 id="drive-listing-heading" ref={listHeading} tabIndex={-1}>{listing.location}</h3>
        {listing.incomplete && <p>This is a partial result set. Refine the search or open a smaller folder.</p>}
        {listing.files.length > 0 ? <ul aria-label="Drive files">
          {listing.files.map((file, index) => <li key={index}>
            <div className="drive-file-details">
              <strong dir="auto">{file.name}</strong>
              <span>{driveFileDetails(file)}</span>
            </div>
            {file.kind === 'folder' ? <button className="secondary-action" type="button" disabled={blocked}
              aria-label={'Open folder ' + file.name} onClick={() => void run({ kind: 'openFolder', listId: listing.listId, index })}>Open</button> :
              file.previewAvailable ? <button className="secondary-action" type="button" disabled={blocked}
                aria-label={'Preview ' + file.name} onClick={event => {
                  opener.current = event.currentTarget;
                  void run({ kind: 'preview', listId: listing.listId, index });
                }}>Preview</button> : null}
          </li>)}
        </ul> : <p>No files on this page.</p>}
        <div className="settings-actions drive-actions drive-pagination">
          {listing.canUp && <button type="button" className="secondary-action" disabled={blocked} onClick={() => void run({ kind: 'up', listId: listing.listId })}>Back to parent</button>}
          <button type="button" className="secondary-action" disabled={blocked || !listing.hasPrevious} onClick={() => void run({ kind: 'previous', listId: listing.listId })}>Previous page</button>
          <span>Page {listing.page}</span>
          <button type="button" className="secondary-action" disabled={blocked || !listing.hasNext} onClick={() => void run({ kind: 'next', listId: listing.listId })}>Next page</button>
        </div>
      </section>}
      {preview && <article className="drive-preview" aria-label="Drive text preview">
        <button ref={back} type="button" className="secondary-action" onClick={() => {
          setPreview(null);
          requestAnimationFrame(() => opener.current?.focus());
        }}>Back to files</button>
        <h3 dir="auto">{preview.file.name}</h3>
        <p>{driveFileDetails(preview.file)}</p>
        {preview.file.kind === 'spreadsheet' && <p>First worksheet, shown as CSV.</p>}
        <pre dir="auto">{preview.text || '(Empty file)'}</pre>
        {preview.truncated && <p>Only the first 32,000 characters are shown.</p>}
      </article>}
    </>}
    {feedback && <p className="inline-state" role={failed ? 'alert' : 'status'}>{feedback}</p>}
  </section>;
}
