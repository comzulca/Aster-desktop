export type OutlookStatus =
  | { state: 'disconnected' }
  | { state: 'awaitingSignIn'; userCode: string; verificationUri: string; expiresIn: number; checkIn: number }
  | { state: 'connected'; expiresIn: number };

export type OutlookIntent =
  | { kind: 'connect'; clientId: string }
  | { kind: 'checkSignIn' }
  | { kind: 'inbox' }
  | { kind: 'search'; query: string }
  | { kind: 'read'; listId: string; index: number }
  | { kind: 'disconnect' };

interface MailMetadata {
  subject: string;
  sender: string;
  receivedAt: string;
}
export interface OutlookSummary extends MailMetadata { preview: string }
export interface OutlookMessage extends MailMetadata { body: string; truncated: boolean }
export type OutlookReply =
  | { kind: 'status'; status: OutlookStatus }
  | { kind: 'messages'; listId: string; messages: OutlookSummary[]; moreAvailable: boolean }
  | { kind: 'message'; message: OutlookMessage };

export const validClientId = (value: string) =>
  /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(value) &&
  value !== '00000000-0000-0000-0000-000000000000';

export function validSearch(value: string) {
  return Boolean(value.trim()) && Array.from(value).length <= 120 &&
    !/["\\:\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(value);
}

const object = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const text = (value: unknown, max: number) => typeof value === 'string' && value.length <= 2 * max;
const seconds = (value: unknown, min: number, max: number) =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= min && value <= max;

export function validOutlookStatus(value: unknown): value is OutlookStatus {
  if (!object(value)) return false;
  if (value.state === 'disconnected') return true;
  if (value.state === 'connected') return seconds(value.expiresIn, 1, 3600);
  return value.state === 'awaitingSignIn' && seconds(value.expiresIn, 1, 900) &&
    seconds(value.checkIn, 0, 900) && typeof value.userCode === 'string' &&
    /^[a-z0-9-]{4,32}$/i.test(value.userCode) &&
    (value.verificationUri === 'https://microsoft.com/devicelogin' ||
      value.verificationUri === 'https://www.microsoft.com/devicelogin');
}

const metadata = (value: Record<string, unknown>) =>
  text(value.subject, 320) && text(value.sender, 320) && text(value.receivedAt, 64);

export function validOutlookReply(value: unknown, intent: OutlookIntent): value is OutlookReply {
  if (!object(value)) return false;
  switch (intent.kind) {
    case 'inbox':
    case 'search':
      return value.kind === 'messages' && typeof value.listId === 'string' && /^[1-9][0-9]{0,19}$/.test(value.listId) &&
        Array.isArray(value.messages) && value.messages.length <= 20 &&
        value.messages.every(message => object(message) && metadata(message) && text(message.preview, 256)) &&
        typeof value.moreAvailable === 'boolean';
    case 'read':
      return value.kind === 'message' && object(value.message) && metadata(value.message) &&
        text(value.message.body, 32_000) && typeof value.message.truncated === 'boolean';
    case 'disconnect':
      return value.kind === 'status' && validOutlookStatus(value.status) && value.status.state === 'disconnected';
    case 'connect':
      return value.kind === 'status' && validOutlookStatus(value.status) && value.status.state === 'awaitingSignIn';
    case 'checkSignIn':
      return value.kind === 'status' && validOutlookStatus(value.status) && value.status.state !== 'disconnected';
  }
}

const errors: Record<string, string> = {
  cancelled: 'The Windows review was cancelled.',
  outlook_cancelled: 'The Outlook request was cancelled.',
  connector_preview_disabled: 'This connector is disabled in the default build.',
  outlook_unavailable: 'Outlook_Email requires the Aster Windows host.',
  outlook_status_invalid: 'The Outlook session could not be verified.',
  host_unavailable: 'Outlook_Email requires the Aster Windows host.',
  outlook_client_id_invalid: 'Enter a valid Microsoft Entra application (client) ID.',
  outlook_sign_in_expired: 'The Microsoft sign-in code expired. Start a new sign-in.',
  outlook_sign_in_unavailable: 'Start a Microsoft sign-in to get a new code.',
  outlook_sign_in_declined: 'Microsoft reports that access was declined.',
  outlook_sign_in_failed: 'Microsoft could not complete sign-in. Check the public client registration.',
  outlook_check_too_soon: 'Wait for the sign-in timer before checking again.',
  outlook_already_active: 'End the current Outlook session before starting another sign-in.',
  outlook_authorisation_invalid: 'Microsoft returned an unexpected permission grant. Check the Mail.Read registration.',
  outlook_permission_unavailable: 'Microsoft denied this action. Check the Mail.Read consent and mailbox access.',
  outlook_reconnect_required: 'The Microsoft session expired or was revoked. Sign in again.',
  outlook_not_connected: 'Connect the Outlook account before using the mailbox.',
  outlook_query_invalid: 'Enter a search phrase of up to 120 characters without quotes, backslashes or colons.',
  outlook_selection_expired: 'Load inbox or search results again to select a message.',
  outlook_resource_unavailable: 'The selected message or mailbox is no longer available.',
  outlook_response_limit: 'Microsoft returned more data than Outlook_Email can display.',
  outlook_plain_text_unavailable: 'Microsoft did not provide a plain-text version of this message.',
  outlook_rate_limited: 'Microsoft is limiting requests. Wait before trying again.',
  busy: 'Wait for the current Aster request to finish.',
  native_dialog_busy: 'Finish the active Windows operation before trying again.',
};

export function outlookError(error: unknown) {
  const code = typeof error === 'string' ? error : error instanceof Error ? error.message : '';
  return Object.hasOwn(errors, code) ? errors[code] : 'Outlook could not complete the request. Try again in a moment.';
}
