// Closed Calendar IPC presentation contract. Host remains the security boundary.
export type CalendarMode = 'agenda' | 'availability';
export type CalendarIntent = { kind: 'connect'; mode: CalendarMode } | { kind: 'query'; from: string; to: string } | { kind: 'disconnect' };
export type CalendarStatus = { state: 'unavailable' | 'disconnected' } | { state: 'connecting' | 'connected'; mode: CalendarMode; expiresIn: number };
export interface CalendarEvent { title: string; start: string; end: string; allDay: boolean; tentative: boolean }
export interface CalendarBusy { start: string; end: string }
export type CalendarReply = { kind: 'status'; status: CalendarStatus } | { kind: 'agenda'; agenda: { events: CalendarEvent[]; incomplete: boolean } } | { kind: 'availability'; busy: CalendarBusy[] };
export type CalendarData = Exclude<CalendarReply, { kind: 'status' }>;
const DAY = 86_400_000;
const DAY_NS = BigInt(DAY) * 1_000_000n;
const record = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const exact = (v: Record<string, unknown>, keys: string[]) => Object.keys(v).length === keys.length && keys.every(k => Object.prototype.hasOwnProperty.call(v, k));
const mode = (v: unknown): v is CalendarMode => v === 'agenda' || v === 'availability';
export function dateMillis(v: unknown): number | null {
  if (typeof v !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(v)) return null;
  const y = Number(v.slice(0, 4)), m = Number(v.slice(5, 7)), d = Number(v.slice(8, 10));
  if (y < 1900 || y > 2199 || m < 1 || m > 12 || d < 1 || d > 31) return null;
  const ms = Date.UTC(y, m - 1, d);
  const canonical = new Date(ms).toISOString().slice(0, 10);
  return canonical === v ? ms : null;
}
export function validCalendarRange(from: unknown, to: unknown): boolean {
  const a = dateMillis(from), b = dateMillis(to);
  return a !== null && b !== null && b > a && b - a <= 31 * DAY;
}
function timestamp(v: unknown): bigint | null {
  if (typeof v !== 'string' || v.length > 35) return null;
  const match = /^(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$/.exec(v);
  if (!match || match[0] !== v) return null;
  const day = dateMillis(match[1]);
  const h = Number(match[2]), m = Number(match[3]), s = Number(match[4]);
  if (day === null || h > 23 || m > 59 || s > 59) return null;
  const offset = match[6];
  const oh = offset === 'Z' ? 0 : Number(offset.slice(1, 3));
  const om = offset === 'Z' ? 0 : Number(offset.slice(4, 6));
  if (oh > 23 || om > 59 || offset === '-00:00') return null;
  const seconds = h * 3600 + m * 60 + s - (offset[0] === '-' ? -1 : 1) * (oh * 3600 + om * 60);
  return BigInt(day) * 1_000_000n + BigInt(seconds) * 1_000_000_000n + BigInt((match[5] ?? '').padEnd(9, '0'));
}
export function validCalendarIntent(v: unknown): v is CalendarIntent {
  if (!record(v)) return false;
  switch (v.kind) {
    case 'connect': return exact(v, ['kind', 'mode']) && mode(v.mode);
    case 'query': return exact(v, ['kind', 'from', 'to']) && validCalendarRange(v.from, v.to);
    case 'disconnect': return exact(v, ['kind']);
    default: return false;
  }
}
export function validCalendarStatus(v: unknown): v is CalendarStatus {
  if (!record(v)) return false;
  if (v.state === 'unavailable' || v.state === 'disconnected') return exact(v, ['state']);
  return (v.state === 'connecting' || v.state === 'connected') && exact(v, ['state', 'mode', 'expiresIn']) && mode(v.mode) && typeof v.expiresIn === 'number' && Number.isInteger(v.expiresIn) && v.expiresIn >= 1 && v.expiresIn <= (v.state === 'connecting' ? 300 : 3600);
}
function event(v: unknown, a: bigint, b: bigint): v is CalendarEvent {
  if (!record(v) || !exact(v, ['title', 'start', 'end', 'allDay', 'tentative']) || typeof v.title !== 'string' || v.title.length > 480 || [...v.title].length > 240 || !v.title.trim() || /[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(v.title) || typeof v.allDay !== 'boolean' || typeof v.tentative !== 'boolean') return false;
  if (v.allDay) {
    const start = dateMillis(v.start), end = dateMillis(v.end);
    // Date-only events are filtered by Google in the calendar zone; allow
    // adjacent days that might intersect UTC, not unrelated dates.
    return start !== null && end !== null && start < end
      && BigInt(start) * 1_000_000n < b + DAY_NS && BigInt(end) * 1_000_000n > a - DAY_NS;
  }
  const start = timestamp(v.start), end = timestamp(v.end);
  return start !== null && end !== null && start < end && start < b && end > a;
}
function slot(v: unknown, a: bigint, b: bigint): v is CalendarBusy {
  if (!record(v) || !exact(v, ['start', 'end'])) return false;
  const start = timestamp(v.start), end = timestamp(v.end);
  return start !== null && end !== null && start < end && start >= a && end <= b;
}
export function validCalendarReply(v: unknown, intent: CalendarIntent, activeMode?: CalendarMode): v is CalendarReply {
  if (!record(v) || !validCalendarIntent(intent)) return false;
  if (intent.kind === 'connect' || intent.kind === 'disconnect') {
    if (v.kind !== 'status' || !exact(v, ['kind', 'status']) || !validCalendarStatus(v.status)) return false;
    return intent.kind === 'connect' ? v.status.state === 'connected' && v.status.mode === intent.mode : v.status.state === 'disconnected' || v.status.state === 'unavailable';
  }
  const a = BigInt(dateMillis(intent.from)!) * 1_000_000n, b = BigInt(dateMillis(intent.to)!) * 1_000_000n;
  if (activeMode === 'agenda' && v.kind === 'agenda' && exact(v, ['kind', 'agenda']) && record(v.agenda) && exact(v.agenda, ['events', 'incomplete']) && typeof v.agenda.incomplete === 'boolean' && Array.isArray(v.agenda.events) && v.agenda.events.length <= 100) return [...v.agenda.events].every(e => event(e, a, b));
  if (activeMode === 'availability' && v.kind === 'availability' && exact(v, ['kind', 'busy']) && Array.isArray(v.busy) && v.busy.length <= 256) return [...v.busy].every(e => slot(e, a, b));
  return false;
}
// Generation checks make late responses from old sessions/operations inert in the renderer.
export class CalendarTicket {
  private revision = 0;
  next(): number { return ++this.revision; }
  current(ticket: number): boolean { return ticket === this.revision; }
}
export function calendarError(error: unknown): string {
  switch (error) {
    case 'connector_preview_disabled': return 'This connector is disabled in the default build.';
    case 'calendar_range_invalid': return 'Choose a UTC date range of one to 31 days.';
    case 'cancelled': case 'google_cancelled': case 'google_sign_in_declined': return 'The operation was cancelled or declined.';
    case 'calendar_not_connected': case 'calendar_token_rejected': case 'google_sign_in_expired': return 'The session expired or was rejected. Connect again.';
    case 'google_rate_limited': return 'Google limited this request. No automatic retry was made.';
    case 'calendar_provider_denied': return 'Google did not authorise or complete this query.';
    case 'calendar_availability_unverified': return 'Google could not verify availability for this calendar. Do not assume the interval is free.';
    case 'calendar_response_limit': case 'google_response_limit': return 'The result exceeded the safety limit. Choose a shorter date range.';
    case 'google_client_file_invalid': return 'Select a valid Google Desktop OAuth client JSON file.';
    default: return 'The calendar operation could not be verified. No automatic retry was made.';
  }
}
