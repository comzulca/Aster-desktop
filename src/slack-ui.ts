import { utf8Bytes } from './policy';

export type SlackIntent =
  | { action: 'status' }
  | { action: 'connect'; workspaceId: string; channelId: string }
  | { action: 'read' | 'disconnect'; sessionId: string }
  | { action: 'send'; sessionId: string; text: string }
  | { action: 'acknowledge'; operationId: string };

export interface SlackConnection {
  sessionId: string;
  workspaceId: string;
  botId: string;
  channel: { id: string; name: string };
  canPost: boolean;
}

export interface SlackStatus {
  result: 'status';
  connection: SlackConnection | null;
  journalAvailable: boolean;
  pending: { operationId: string; workspaceId: string; channelId: string } | null;
}

export interface SlackMessage { ts: string; text: string; truncated: boolean }
export type SlackResult =
  | SlackStatus
  | { result: 'messages'; sessionId: string; messages: SlackMessage[] }
  | { result: 'posted'; sessionId: string; ts: string };

export type SlackConnector = (input: SlackIntent) => Promise<unknown>;

const exact = (value: unknown, ...keys: string[]): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value) &&
  Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key));

const matches = (value: unknown, format: RegExp) => typeof value === 'string' && format.test(value);
export const workspaceIdValid = (value: unknown) => matches(value, /^T[A-Z0-9]{1,31}$/);
export const channelIdValid = (value: unknown) => matches(value, /^C[A-Z0-9]{1,31}$/);
const operationIdValid = (value: unknown) => matches(value, /^[a-f0-9]{32}$/);
const timestampValid = (value: unknown) => matches(value, /^\d{1,16}\.\d{6}$/);

function connectionValid(value: unknown): value is SlackConnection {
  return exact(value, 'sessionId', 'workspaceId', 'botId', 'channel', 'canPost') &&
    operationIdValid(value.sessionId) && workspaceIdValid(value.workspaceId) && matches(value.botId, /^B[A-Z0-9]{1,31}$/) &&
    typeof value.canPost === 'boolean' && exact(value.channel, 'id', 'name') &&
    channelIdValid(value.channel.id) && matches(value.channel.name, /^[a-z0-9_-]{1,80}$/);
}

export function slackStatusValid(value: unknown): value is SlackStatus {
  if (!exact(value, 'result', 'connection', 'journalAvailable', 'pending') || value.result !== 'status' ||
      typeof value.journalAvailable !== 'boolean' || !(value.connection === null || connectionValid(value.connection))) return false;
  return value.pending === null || (value.journalAvailable && exact(value.pending, 'operationId', 'workspaceId', 'channelId') &&
    operationIdValid(value.pending.operationId) && workspaceIdValid(value.pending.workspaceId) && channelIdValid(value.pending.channelId));
}

export function slackResultValid(value: unknown, input: SlackIntent): value is SlackResult {
  if (input.action === 'read') {
    return exact(value, 'result', 'sessionId', 'messages') && value.result === 'messages' &&
      value.sessionId === input.sessionId && Array.isArray(value.messages) && value.messages.length <= 10 &&
      new Set(value.messages.map(message => message?.ts)).size === value.messages.length &&
      value.messages.every(message => exact(message, 'ts', 'text', 'truncated') &&
        timestampValid(message.ts) && typeof message.text === 'string' && message.text.length > 0 &&
        utf8Bytes(message.text) <= 2048 && typeof message.truncated === 'boolean');
  }
  if (input.action === 'send') {
    return exact(value, 'result', 'sessionId', 'ts') && value.result === 'posted' &&
      value.sessionId === input.sessionId && timestampValid(value.ts);
  }
  if (!slackStatusValid(value)) return false;
  if (input.action === 'connect') {
    return value.connection?.workspaceId === input.workspaceId && value.connection.channel.id === input.channelId;
  }
  if (input.action === 'disconnect') return value.connection === null;
  if (input.action === 'acknowledge') return value.journalAvailable && value.pending === null;
  return true;
}

export function slackDraftValid(text: string): boolean {
  // LF is the only control character displayed in the exact native review.
  return Boolean(text.trim()) && utf8Bytes(text) <= 2000 &&
    !/[<>\u0000-\u0009\u000b-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(text);
}
