import { useEffect, useRef } from 'react';
import type { MailMessage, MailPage } from './mailbox';

export function MailboxResults({ provider, page, message, disabled, onRead, onBack }: {
  provider: string;
  page: MailPage;
  message: MailMessage | null;
  disabled: boolean;
  onRead: (listId: string, index: number) => void;
  onBack: () => void;
}) {
  const opener = useRef<HTMLButtonElement | null>(null);
  const back = useRef<HTMLButtonElement>(null);
  useEffect(() => { if (message) back.current?.focus(); }, [message]);
  return <>
    <div className="mailbox-results" hidden={Boolean(message)}>
      <h3>Messages</h3>
      {page.moreAvailable && <p>Showing the first page. Refine your search to find specific messages.</p>}
      {page.messages.length === 0 ? <p>No messages found.</p> :
        <ul aria-label={provider + ' messages'}>{page.messages.map((mail, index) => <li key={index}>
          <button className="mailbox-result" type="button" disabled={disabled} onClick={event => {
            opener.current = event.currentTarget;
            onRead(page.listId, index);
          }}>
            <strong>{mail.subject || '(No subject)'}</strong>
            <span>{[mail.sender, mail.receivedAt].filter(Boolean).join(' · ')}</span>
            {mail.preview && <span>{mail.preview}</span>}
          </button>
        </li>)}</ul>}
    </div>
    {message && <article className="mailbox-message" aria-label={provider + ' message'}>
      <button ref={back} className="secondary-action" type="button" onClick={() => {
        onBack();
        requestAnimationFrame(() => opener.current?.focus());
      }}>Back to results</button>
      <h3>{message.subject || '(No subject)'}</h3>
      <p>{[message.sender, message.receivedAt].filter(Boolean).join(' · ')}</p>
      <pre>{message.body || '(Empty message)'}</pre>
      {message.truncated && <p>Only the first 32,000 characters are shown.</p>}
    </article>}
  </>;
}
