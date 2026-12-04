import { useEffect, useRef, useState } from 'react';
import {
  channelIdValid, slackDraftValid, slackResultValid, slackStatusValid, workspaceIdValid,
  type SlackConnector, type SlackIntent, type SlackMessage, type SlackStatus,
} from './slack-ui';

const errors: Record<string, string> = {
  connector_preview_disabled: 'This connector is disabled in the default build.',
  cancelled: 'Cancelled in Windows.',
  caller_denied: 'Slack requires the bundled Aster window.',
  slack_unsupported: 'Slack requires the Windows host.',
  slack_offline: 'Slack access is disabled in this host.',
  slack_busy: 'Another Slack action is still running.',
  native_dialog_busy: 'Finish the open Windows review first.',
  native_review_unavailable: 'The Windows review could not be opened.',
  native_review_expired: 'The Windows review expired. Start a new review.',
  aster_version_expired: 'Update Aster before connecting to Slack.',
  slack_invalid_input: 'Check the workspace ID, channel ID or message text.',
  slack_credentials: 'Slack did not accept the dedicated bot token.',
  slack_permissions: 'Check the bot’s Slack app permissions and reconnect.',
  slack_workspace: 'The bot belongs to a different workspace.',
  slack_channel: 'Choose an active public channel in this workspace and invite the bot.',
  slack_channel_changed: 'The channel changed. Verify it in Slack before reconnecting.',
  slack_session_changed: 'The Slack connection changed. Verify its status before continuing.',
  slack_rate_limited: 'Slack limited this request. Wait before trying again.',
  slack_journal: 'The protected Slack posting record is unavailable.',
  slack_delivery_pending: 'Check the pending message in Slack before posting again.',
  slack_delivery_changed: 'The pending Slack record changed. Check its current status.',
  slack_delivery_unknown: 'Slack did not confirm the outcome. Check the channel before attempting another post.',
  slack_receipt_unavailable: 'Slack confirmed publication, but Aster could not save the receipt. Check the channel before posting again.',
};

const errorText = (error: unknown) => {
  const key = typeof error === 'string' ? error : '';
  return Object.hasOwn(errors, key) ? errors[key] : 'The Slack operation could not be verified.';
};

export function SlackPlugin({ connector, locked, onWorking, onClose }: {
  connector: SlackConnector;
  locked: boolean;
  onWorking: (working: boolean) => void;
  onClose: () => void;
}) {
  const [status, setStatus] = useState<SlackStatus | null>(null);
  const [workspaceId, setWorkspaceId] = useState('');
  const [channelId, setChannelId] = useState('');
  const [draft, setDraft] = useState('');
  const [messages, setMessages] = useState<SlackMessage[] | null>(null);
  const [notice, setNotice] = useState('Checking local Slack status…');
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(true);
  const working = useRef(false);
  const connection = status?.connection;
  const awaiting = status?.pending;

  useEffect(() => {
    let open = true;
    setChecking(true);
    void connector({ action: 'status' }).then(reply => {
      if (!slackStatusValid(reply)) throw new Error('slack_status_invalid');
      if (open) { setStatus(reply); setNotice(''); }
    }).catch(error => { if (open) setNotice(errorText(error)); }).finally(() => { if (open) setChecking(false); });
    return () => { open = false; };
  }, [connector]);

  async function act(input: SlackIntent, close = false) {
    if (locked || checking || working.current) return;
    working.current = true;
    setBusy(true);
    onWorking(true);
    setNotice(input.action === 'status' ? 'Checking local Slack status…' : 'Working on the Slack request…');
    if (input.action === 'read') setMessages(null);
    try {
      const reply = await connector(input);
      if (!slackResultValid(reply, input)) throw new Error('slack_reply_invalid');
      if (reply.result === 'status') {
        setStatus(reply);
        if (!reply.connection || reply.connection.sessionId !== connection?.sessionId) {
          setMessages(null);
          setDraft('');
        }
        setNotice(input.action === 'acknowledge' ? 'The local posting block was cleared.' : '');
      } else if (reply.result === 'messages') {
        setMessages(reply.messages);
        setNotice(reply.messages.length ? '' : 'Slack returned no recent text messages.');
      } else {
        setDraft('');
        setNotice('Posted to Slack. Message reference ' + reply.ts + '.');
      }
      if (close) onClose();
    } catch (error) {
      const unverifiedPost = input.action === 'send' && (typeof error !== 'string' || !Object.hasOwn(errors, error));
      setNotice(unverifiedPost ? 'Aster could not verify the outcome. Check Slack before attempting another post.' : errorText(error));
      if (unverifiedPost || error === 'slack_delivery_unknown' || error === 'slack_receipt_unavailable') setDraft('');
      if (input.action !== 'status' && error !== 'cancelled') {
        try {
          const next = await connector({ action: 'status' });
          if (!slackStatusValid(next)) throw new Error('slack_status_invalid');
          setStatus(next);
          if (next.connection?.sessionId !== connection?.sessionId) {
            setMessages(null);
            setDraft('');
          }
        } catch {
          setStatus(null);
          setMessages(null);
        }
      }
    } finally {
      working.current = false;
      onWorking(false);
      setBusy(false);
    }
  }

  const disabled = locked || busy || checking;
  return <>
    <h4>Slack</h4>
    {!status && <button className="secondary-action" disabled={disabled} onClick={() => void act({ action: 'status' })}>Check local status</button>}
    {status && !connection && <form className="package-editor" onSubmit={event => {
      event.preventDefault();
      if (workspaceIdValid(workspaceId) && channelIdValid(channelId)) void act({ action: 'connect', workspaceId, channelId });
    }}>
      <p>Use a dedicated Slack bot invited to an internal public channel. Enter its token in the Windows dialogue.</p>
      <label>Workspace ID<input autoComplete="off" spellCheck={false} maxLength={32} value={workspaceId} disabled={disabled}
        onChange={event => setWorkspaceId(event.target.value)}/></label>
      <label>Channel ID<input autoComplete="off" spellCheck={false} maxLength={32} value={channelId} disabled={disabled}
        onChange={event => setChannelId(event.target.value)}/></label>
      <button className="primary-action" type="submit" disabled={disabled || !workspaceIdValid(workspaceId) || !channelIdValid(channelId)}>Connect in Windows</button>
    </form>}
    {connection && <div>
      <p>Connected as bot <strong>{connection.botId}</strong> to <strong>#{connection.channel.name}</strong> ({connection.channel.id}) in workspace {connection.workspaceId}.</p>
      <div className="settings-actions">
        <button className="secondary-action" disabled={disabled} onClick={() => void act({ action: 'read', sessionId: connection.sessionId })}>Review read in Windows</button>
        <button className="secondary-action" disabled={disabled} onClick={() => void act({ action: 'disconnect', sessionId: connection.sessionId })}>Disconnect Slack</button>
      </div>
      {messages && messages.length > 0 && <ol className="slack-messages" aria-label="Recent Slack messages">
        {messages.map(message => <li key={message.ts}>
          <p>{message.text}</p>
          {message.truncated && <small>Message shortened for display.</small>}
        </li>)}
      </ol>}
      {connection.canPost && <form className="package-editor" onSubmit={event => {
        event.preventDefault();
        if (status?.journalAvailable && !awaiting && slackDraftValid(draft)) void act({ action: 'send', sessionId: connection.sessionId, text: draft });
      }}>
        <label>Message to Slack<textarea value={draft} maxLength={2000} rows={4} disabled={disabled || !status?.journalAvailable || Boolean(awaiting)}
          onChange={event => setDraft(event.target.value)}/></label>
        <p>Plain text up to 2,000 UTF-8 bytes. Leave out angle brackets.</p>
        <button className="primary-action" type="submit" disabled={disabled || !status?.journalAvailable || Boolean(awaiting) || !slackDraftValid(draft)}>Review post in Windows</button>
      </form>}
      {!connection.canPost && <p>This bot has read-only access.</p>}
    </div>}
    {awaiting && <div className="inline-state">
      <p>Check workspace {awaiting.workspaceId}, channel {awaiting.channelId}, in Slack before acknowledging the pending post.</p>
      <button className="secondary-action" disabled={disabled} onClick={() => void act({ action: 'acknowledge', operationId: awaiting.operationId })}>Review pending post in Windows</button>
    </div>}
    {status && !status.journalAvailable && <p>The protected posting record is currently unavailable.</p>}
    <p role="status">{notice}</p>
    <button className="secondary-action" disabled={disabled} onClick={() => {
      if (connection) void act({ action: 'disconnect', sessionId: connection.sessionId }, true);
      else onClose();
    }}>Close Slack</button>
  </>;
}
