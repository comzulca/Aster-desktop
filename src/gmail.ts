import { objectRecord, validMailMessage, validMailPage } from './mailbox';
import type { MailMessage, MailPage } from './mailbox';

export type GmailStatus =
  | { state: 'disconnected' }
  | { state: 'awaitingBrowser'; expiresIn: number }
  | { state: 'connected'; expiresIn: number }
  | { state: 'signInFailed'; reason: string };

export type GmailIntent =
  | { kind: 'connect' }
  | { kind: 'disconnect' }
  | { kind: 'inbox' }
  | { kind: 'search'; query: string }
  | { kind: 'read'; listId: string; index: number };

export type GmailReply =
  | { kind: 'status'; status: GmailStatus }
  | MailPage
  | { kind: 'message'; message: MailMessage };

export function validGmailStatus(value: unknown): value is GmailStatus {
  if (!objectRecord(value)) return false;
  if (value.state === 'disconnected') return true;
  if (value.state === 'signInFailed') return typeof value.reason === 'string' && /^gmail_[a-z_]{1,48}$/.test(value.reason);
  return (value.state === 'awaitingBrowser' || value.state === 'connected') &&
    typeof value.expiresIn === 'number' && Number.isSafeInteger(value.expiresIn) &&
    value.expiresIn >= 1 && value.expiresIn <= (value.state === 'awaitingBrowser' ? 180 : 3600);
}

export function validGmailReply(value: unknown, input: GmailIntent): value is GmailReply {
  if (!objectRecord(value)) return false;
  switch (input.kind) {
    case 'inbox':
    case 'search':
      return validMailPage(value, 10, 96);
    case 'read':
      return value.kind === 'message' && validMailMessage(value.message, 96);
    case 'connect':
      return value.kind === 'status' && validGmailStatus(value.status) && value.status.state === 'awaitingBrowser';
    case 'disconnect':
      return value.kind === 'status' && validGmailStatus(value.status) && value.status.state === 'disconnected';
  }
}

export function validGmailQuery(query: string) {
  return Boolean(query.trim()) && Array.from(query).length <= 200 &&
    !/[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/u.test(query);
}

const errors: Record<string, string> = {
  cancelled: 'The Windows operation was cancelled.',
  connector_preview_disabled: 'This connector is disabled in the default build.',
  gmail_host_unavailable: 'Gmail requires the Aster Windows host.',
  host_unavailable: 'Gmail requires the Aster Windows host.',
  gmail_client_file_invalid: 'Select the OAuth client JSON downloaded for a Google Desktop app.',
  gmail_oauth_unavailable: 'Aster could not start local Gmail sign-in.',
  gmail_browser_unavailable: 'Aster could not open Google in the system browser.',
  gmail_already_active: 'End the current Gmail session before connecting again.',
  gmail_sign_in_declined: 'The Google sign-in was declined.',
  gmail_sign_in_expired: 'The sign-in expired. Connect again to start a new attempt.',
  gmail_sign_in_rejected: 'Google rejected sign-in. Check the Desktop OAuth client and consent settings.',
  gmail_authorisation_invalid: 'Google returned an unexpected permission grant.',
  gmail_status_invalid: 'The Gmail session could not be verified.',
  gmail_response_invalid: 'Gmail returned an unexpected response.',
  gmail_response_limit: 'Gmail returned more data than Aster can display.',
  gmail_cancelled: 'The Gmail operation was cancelled.',
  gmail_callback_limit: 'The local sign-in stopped. Connect again to retry.',
  gmail_not_connected: 'Connect Gmail to view your mailbox.',
  gmail_reconnect_required: 'Your Gmail session expired or access was revoked. Connect again.',
  gmail_permission_unavailable: 'Google denied access. Check Gmail API and account permissions.',
  gmail_resource_unavailable: 'The selected Gmail message is no longer available.',
  gmail_rate_limited: 'Google is limiting requests. Wait before trying again.',
  gmail_selection_expired: 'Load the inbox or search again to select a message.',
  gmail_text_unavailable: 'This message has no supported plain-text body.',
  gmail_query_invalid: 'Enter a Gmail search of up to 200 characters.',
  busy: 'Wait for the current Aster request to finish.',
  native_dialog_busy: 'Finish the active Windows operation before trying again.',
};

export function gmailError(error: unknown) {
  const code = typeof error === 'string' ? error : error instanceof Error ? error.message : '';
  return Object.hasOwn(errors, code) ? errors[code] : 'Gmail could not complete the request. Try again in a moment.';
}
