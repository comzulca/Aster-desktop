interface MailMetadata {
  subject: string;
  sender: string;
  receivedAt: string;
}

export interface MailSummary extends MailMetadata { preview: string }
export interface MailMessage extends MailMetadata { body: string; truncated: boolean }
export interface MailPage {
  kind: 'messages';
  listId: string;
  messages: MailSummary[];
  moreAvailable: boolean;
}

export const objectRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const text = (value: unknown, max: number) => typeof value === 'string' && value.length <= 2 * max;
const metadata = (value: Record<string, unknown>, dateLimit: number) =>
  text(value.subject, 320) && text(value.sender, 320) && text(value.receivedAt, dateLimit);

export function validMailPage(value: Record<string, unknown>, pageSize: number, dateLimit: number): value is Record<string, unknown> & MailPage {
  return value.kind === 'messages' && typeof value.listId === 'string' && /^[1-9][0-9]{0,19}$/.test(value.listId) &&
    Array.isArray(value.messages) && value.messages.length <= pageSize &&
    value.messages.every(message => objectRecord(message) && metadata(message, dateLimit) && text(message.preview, 256)) &&
    typeof value.moreAvailable === 'boolean';
}

export function validMailMessage(value: unknown, dateLimit: number): value is MailMessage {
  return objectRecord(value) && metadata(value, dateLimit) &&
    text(value.body, 32_000) && typeof value.truncated === 'boolean';
}
