import { DEFAULT_MODEL, type AppStatus, type AttachmentSummary, type Conversation, type ConversationSummary, type StreamEvent } from './types';

export const MODEL_LABEL = 'GPT-6 Luna · Standard';
export const MAX_MESSAGE_BYTES = 32 * 1024;
export const MAX_CONVERSATION_BYTES = 512 * 1024;
export const MAX_CONVERSATION_ENTRIES = 256;
export const REASONING_EFFORTS = ['minimal', 'low', 'medium', 'high', 'xhigh'] as const;
const terminalStates = ['completed', 'failed', 'cancelled', 'truncated', 'refused'] as const;
const record = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const exact = (v: Record<string, unknown>, keys: string[]) => Object.keys(v).sort().join('|') === [...keys].sort().join('|');
export function isStringChoice(value: unknown, choices: readonly string[]): boolean {
  return typeof value === 'string' && choices.includes(value);
}
export const validId = (v: unknown): v is string => typeof v === 'string' && /^[A-Za-z0-9_-]{1,80}$/.test(v);
const safeInteger = (v: unknown): v is number => typeof v === 'number' && Number.isSafeInteger(v) && v >= 0;
const integerString = (v: unknown): v is string => typeof v === 'string' && /^(0|[1-9][0-9]{0,24})$/.test(v);
export const utf8Bytes = (text: string) => new TextEncoder().encode(text).length;
export function validMessage(text: string): boolean {
  // Reject unpaired surrogates rather than changing the bytes that are reviewed.
  return Boolean(text.trim()) && !text.includes('\0') && !/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/u.test(text) && utf8Bytes(text) <= MAX_MESSAGE_BYTES;
}
export const MONTHLY_CAP_MAX_PENCE = 1_000_000;
export const DEFAULT_FIRST_REMAINING_BPS = 1000;
export const DEFAULT_SECOND_REMAINING_BPS = 500;
export const DEFAULT_UK_VAT_BPS = 2000;
function validMonthlyPolicy(value: unknown, limit: unknown): boolean {
  if (value === null) return limit === '89000000000'; // Read-only historical ledger view before review.
  if (!record(value) || !exact(value, ['limitPence','firstRemainingBps','secondRemainingBps','taxBps'])) return false;
  const { limitPence, firstRemainingBps, secondRemainingBps, taxBps } = value;
  return safeInteger(limitPence) && limitPence > 0 && limitPence <= MONTHLY_CAP_MAX_PENCE &&
    limit === (BigInt(limitPence) * 10_000_000n).toString() &&
    safeInteger(firstRemainingBps) && firstRemainingBps > 0 && firstRemainingBps < 10_000 &&
    safeInteger(secondRemainingBps) && secondRemainingBps > 0 && secondRemainingBps < firstRemainingBps &&
    safeInteger(taxBps) && taxBps <= 10_000;
}
export function monthlyCapPence(value: string): number | null {
  if (!/^(0|[1-9][0-9]{0,4})(\.[0-9]{1,2})?$/.test(value)) return null;
  const [whole, fraction = ''] = value.split('.');
  const pennies = Number(whole) * 100 + Number(fraction.padEnd(2, '0'));
  return pennies > 0 && pennies <= MONTHLY_CAP_MAX_PENCE ? pennies : null;
}
export function percentBasisPoints(value: string): number | null {
  if (!/^(0|[1-9][0-9]{0,2})(\.[0-9]{1,2})?$/.test(value)) return null;
  const [whole, fraction = ''] = value.split('.');
  const basis = Number(whole) * 100 + Number(fraction.padEnd(2, '0'));
  return basis <= 10_000 ? basis : null;
}
export function validStatus(v: unknown): v is AppStatus {
  if (!record(v) || !exact(v, ['protocolVersion','policyVersion','configured','credentialAvailable','credentialValidation','defaultModel','models','activeRequest','projectSelected','projectLabel','capabilities','availability','contributor','historyAvailable','budget'])) return false;
  if (v.protocolVersion !== 6 || v.policyVersion !== 4 || v.defaultModel !== DEFAULT_MODEL ||
      !['configured','credentialAvailable','activeRequest','historyAvailable'].every(k => typeof v[k] === 'boolean') ||
      !isStringChoice(v.credentialValidation, ['missing','unverified','valid','invalid','unavailable']) ||
      v.projectSelected !== false || v.projectLabel !== null || !Array.isArray(v.models) || v.models.length !== 1 ||
      !record(v.models[0]) || !exact(v.models[0], ['id','label']) || v.models[0].id !== DEFAULT_MODEL ||
      typeof v.models[0].label !== 'string' || v.models[0].label.length > 100 ||
      !isStringChoice(v.availability, ['qualification_required','version_expired','needs_terms','needs_credential','needs_budget','budget_limit_reached','attention_required','ready','busy','unsupported'])) return false;
  const c = v.capabilities, t = v.contributor, b = v.budget;
  if (!record(c) || !exact(c, ['projectRead','proposals','applyNewFile','applyExistingFile','attachmentImport']) || typeof c.attachmentImport !== 'boolean' || ['projectRead','proposals','applyNewFile','applyExistingFile'].some(key => c[key] !== false) ||
      !record(t) || !exact(t, ['termsRevision','accepted','eligible']) || typeof t.termsRevision !== 'string' || t.termsRevision.length > 100 || typeof t.accepted !== 'boolean' || typeof t.eligible !== 'boolean' ||
      !record(b) || !exact(b, ['accountId','pending','configured','period','limitNanoGbp','spentNanoGbp','reservedNanoGbp','remainingNanoGbp','warningLevel','limitReached','monthResetsAt','monthlyPolicy','fiscalProfileConfigured','requiresReconciliation','configurationExpiresAt','configurationMaxUntil']) ||
      !(b.accountId === null || (typeof b.accountId === 'string' && /^[a-f0-9]{32}$/.test(b.accountId))) ||
      !['configured','limitReached','fiscalProfileConfigured','requiresReconciliation'].every(k => typeof b[k] === 'boolean') ||
      !(b.period === null || (typeof b.period === 'string' && /^\d{4}-\d{2}$/.test(b.period))) ||
      !['limitNanoGbp','spentNanoGbp','reservedNanoGbp','remainingNanoGbp'].every(k => integerString(b[k])) ||
      !validMonthlyPolicy(b.monthlyPolicy, b.limitNanoGbp) || !(b.configurationExpiresAt === null || safeInteger(b.configurationExpiresAt)) ||
      !(b.warningLevel === 0 || b.warningLevel === 1 || b.warningLevel === 2) ||
      !(b.monthResetsAt === null || (safeInteger(b.monthResetsAt) && b.monthResetsAt > 0 && b.monthResetsAt <= 8_640_000_000_000)) ||
      ((b.period === null) !== (b.monthResetsAt === null)) ||
      (b.limitReached && (b.monthResetsAt === null || b.monthlyPolicy === null || b.remainingNanoGbp !== '0')) ||
      (b.configured && (b.monthlyPolicy === null || !b.fiscalProfileConfigured)) ||
      (b.fiscalProfileConfigured && (b.accountId === null || b.configurationExpiresAt === null)) ||
      !(b.configurationMaxUntil === null || (safeInteger(b.configurationMaxUntil) && b.configurationMaxUntil > 0 && b.configurationMaxUntil <= 8_640_000_000_000))) return false;
  if (!Array.isArray(b.pending) || b.pending.length > 1024 || !b.pending.every(item => record(item) && exact(item, ['requestId','period','reservationNanoGbp','dispatched']) && validId(item.requestId) && typeof item.period === 'string' && /^\d{4}-\d{2}$/.test(item.period) && integerString(item.reservationNanoGbp) && typeof item.dispatched === 'boolean') || new Set(b.pending.map(item => item.requestId)).size !== b.pending.length) return false;
  if (v.credentialValidation === 'valid' && (!v.configured || !v.credentialAvailable)) return false;
  if (v.availability === 'qualification_required' && (v.configured || v.credentialAvailable || v.credentialValidation !== 'missing' || v.activeRequest || c.attachmentImport)) return false;
  if (v.availability === 'ready' && (v.credentialValidation !== 'valid' || !v.configured || !v.credentialAvailable || !v.historyAvailable || !t.accepted || !t.eligible || !b.configured || b.configurationMaxUntil === null || b.requiresReconciliation || b.limitReached || v.activeRequest)) return false;
  return true;
}
// Only inert metadata crosses this seam. A renderer path, original bytes or
// echoed approval is not an attachment receipt or file-selection authority.
export function validAttachmentSummaries(value: unknown): value is AttachmentSummary[] {
  if (!Array.isArray(value) || value.length > 4) return false;
  let sourceBytes = 0, processedBytes = 0, pdfPages = 0;
  return value.every(item => {
    if (!(record(item) && exact(item, ['id','kind','label','sourceBytes','processedBytes','pageCount']) &&
    typeof item.id === 'string' && /^[a-f0-9]{32}$/.test(item.id) && isStringChoice(item.kind, ['text','image','pdf']) &&
    typeof item.label === 'string' && Boolean(item.label.trim()) && utf8Bytes(item.label) <= 120 &&
    !/[\u0000-\u001f\u007f-\u009f\u00ad\u034f\u061c\u180e\u200b-\u200f\u202a-\u202e\u2060\u2066-\u2069\ufeff/\\:]/u.test(item.label) &&
    validMessage(item.label) && safeInteger(item.sourceBytes) && item.sourceBytes > 0 && item.sourceBytes <= 8 * 1024 * 1024 &&
    safeInteger(item.processedBytes) && item.processedBytes > 0 && item.processedBytes <= 4 * 1024 * 1024 && safeInteger(item.pageCount) &&
    (item.kind === 'text' ? item.pageCount === 0 && item.processedBytes <= 128 * 1024 : item.kind === 'image' ? item.pageCount === 1 : item.pageCount >= 1 && item.pageCount <= 20))) return false;
    sourceBytes += item.sourceBytes; processedBytes += item.processedBytes;
    if (item.kind === 'pdf') pdfPages += item.pageCount;
    return sourceBytes <= 16 * 1024 * 1024 && processedBytes <= 16 * 1024 * 1024 && pdfPages <= 20;
  }) &&
    new Set(value.map(item => item.id)).size === value.length;
}
export function validStreamEvent(v: unknown): v is StreamEvent {
  if (!record(v) || !validId(v.requestId) || !validId(v.conversationId)) return false;
  if (v.type === 'content') return exact(v, ['requestId','conversationId','type','text']) && typeof v.text === 'string' && utf8Bytes(v.text) <= 256 * 1024;
  return v.type === 'terminal' && exact(v, v.errorCode === undefined ? ['requestId','conversationId','type','status'] : ['requestId','conversationId','type','status','errorCode']) &&
    terminalStates.includes(v.status as typeof terminalStates[number]) && (v.errorCode === undefined || (typeof v.errorCode === 'string' && /^[a-z0-9_]{1,80}$/.test(v.errorCode)));
}
export function validDeleteReceipt(value: unknown): value is { deleted: boolean } {
  if (!record(value) || Reflect.ownKeys(value).length !== 1) return false;
  return typeof Object.getOwnPropertyDescriptor(value, 'deleted')?.value === 'boolean';
}
export function validSummary(v: unknown): v is ConversationSummary {
  return record(v) && exact(v, ['id','title','updatedAt','entryCount']) && validId(v.id) && typeof v.title === 'string' && utf8Bytes(v.title) <= 256 && safeInteger(v.updatedAt) && safeInteger(v.entryCount) && v.entryCount <= MAX_CONVERSATION_ENTRIES;
}
export function validSummaries(v: unknown): v is ConversationSummary[] {
  return Array.isArray(v) && v.length <= 128 && v.every(validSummary) && new Set(v.map(x => x.id)).size === v.length;
}
export function validConversation(v: unknown): v is Conversation {
  if (!record(v) || !exact(v, ['id','title','updatedAt','entries']) || !validSummary({ id: v.id, title: v.title, updatedAt: v.updatedAt, entryCount: Array.isArray(v.entries) ? v.entries.length : -1 }) || !Array.isArray(v.entries)) return false;
  let bytes = 0;
  const ids = new Set<string>();
  return v.entries.every(e => {
    if (!record(e) || !exact(e, e.processedAttachments === undefined ? ['id','role','content','requestId','state'] : ['id','role','content','requestId','state','processedAttachments']) || !validId(e.id) || ids.has(e.id) || !validId(e.requestId) || !isStringChoice(e.role, ['user','assistant']) || typeof e.content !== 'string' || ![...terminalStates, 'interrupted'].includes(e.state as 'completed')) return false;
    if (e.processedAttachments !== undefined && (e.role !== 'user' || !validAttachmentSummaries(e.processedAttachments))) return false;
    ids.add(e.id); bytes += utf8Bytes(e.content);
    return bytes <= MAX_CONVERSATION_BYTES;
  });
}
export function formatGbp(nano: string): string {
  if (!integerString(nano)) return 'Unavailable';
  const value = BigInt(nano), pennies = value / 10_000_000n;
  return `£${(pennies / 100n).toLocaleString('en-GB')}.${(pennies % 100n).toString().padStart(2, '0')}`;
}
export function parseGbp(value: string): string | null {
  if (!/^(0|[1-9][0-9]{0,4})(\.[0-9]{1,9})?$/.test(value)) return null;
  const [pounds, fraction = ''] = value.split('.');
  const nanos = BigInt(pounds) * 1_000_000_000n + BigInt(fraction.padEnd(9, '0'));
  return nanos <= BigInt(MONTHLY_CAP_MAX_PENCE) * 10_000_000n ? nanos.toString() : null;
}
