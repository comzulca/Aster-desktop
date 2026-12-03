import { scalarCount, wellFormedText } from './personalization-ui';
import { utf8Bytes } from './policy';

export type ScheduleRepeat = 'once' | 'daily' | 'weekly';
export interface SchedulePlan { title: string; details: string; startsAt: number; repeat: ScheduleRepeat }
export interface ScheduledTask {
  id: string;
  plan: SchedulePlan;
  paused: boolean;
  nextAt: number | null;
  unreadAt: number | null;
}
export interface ScheduleSnapshot { schemaVersion: 1; revision: number; tasks: ScheduledTask[] }
export type ScheduleAction =
  | { kind: 'create'; plan: SchedulePlan }
  | { kind: 'edit'; id: string; plan: SchedulePlan }
  | { kind: 'setPaused'; id: string; paused: boolean }
  | { kind: 'remove'; id: string }
  | { kind: 'dismiss'; id: string; dueAt: number };
export interface ScheduleUpdate { expectedRevision: number; action: ScheduleAction }

const MIN_TIME = 946_684_800;
const MAX_TIME = 253_402_300_799;
const DAY = 86_400;

function record(input: unknown, keys: string[]): input is Record<string, unknown> {
  return typeof input === 'object' && input !== null && !Array.isArray(input) &&
    Object.keys(input).length === keys.length && keys.every(key => Object.hasOwn(input, key));
}

function minute(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) &&
    value >= MIN_TIME && value <= MAX_TIME && value % 60 === 0;
}

function bounded(value: unknown, characters: number, multiline: boolean): value is string {
  const controls = multiline ? /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/u : /[\u0000-\u001f\u007f-\u009f]/u;
  return typeof value === 'string' && value.length <= characters * 2 && wellFormedText(value) &&
    scalarCount(value) <= characters && utf8Bytes(value) <= characters * 4 && !controls.test(value);
}

export function validSchedulePlan(value: unknown): value is SchedulePlan {
  return record(value, ['title', 'details', 'startsAt', 'repeat']) &&
    bounded(value.title, 80, false) && Boolean(value.title.trim()) && bounded(value.details, 2000, true) &&
    minute(value.startsAt) && (value.repeat === 'once' || value.repeat === 'daily' || value.repeat === 'weekly');
}

function validTask(value: unknown): value is ScheduledTask {
  if (!record(value, ['id', 'plan', 'paused', 'nextAt', 'unreadAt']) ||
      typeof value.id !== 'string' || !/^[a-f0-9]{32}$/u.test(value.id) ||
      !validSchedulePlan(value.plan) || typeof value.paused !== 'boolean') return false;
  const { nextAt, unreadAt, paused, plan } = value;
  const step = plan.repeat === 'weekly' ? DAY * 7 : DAY;
  const occurrence = (time: unknown): time is number => minute(time) && time >= plan.startsAt &&
    (plan.repeat === 'once' ? time === plan.startsAt : (time - plan.startsAt) % step === 0);
  return (nextAt === null || occurrence(nextAt)) && (unreadAt === null || occurrence(unreadAt)) &&
    (!paused || nextAt !== null) && (unreadAt === null || nextAt === null || unreadAt < nextAt);
}

export function validScheduleSnapshot(value: unknown): value is ScheduleSnapshot {
  return record(value, ['schemaVersion', 'revision', 'tasks']) && value.schemaVersion === 1 &&
    typeof value.revision === 'number' && Number.isSafeInteger(value.revision) && value.revision >= 0 &&
    Array.isArray(value.tasks) && value.tasks.length <= 32 && value.tasks.every(validTask) &&
    new Set(value.tasks.map(task => task.id)).size === value.tasks.length;
}

function samePlan(left: SchedulePlan, right: SchedulePlan): boolean {
  return left.title === right.title && left.details === right.details &&
    left.startsAt === right.startsAt && left.repeat === right.repeat;
}

export function sameTask(left: ScheduledTask, right: ScheduledTask): boolean {
  return samePlan(left.plan, right.plan) && left.paused === right.paused &&
    left.nextAt === right.nextAt && left.unreadAt === right.unreadAt;
}

export function confirmsScheduleUpdate(before: ScheduleSnapshot, after: ScheduleSnapshot, action: ScheduleAction): boolean {
  if (after.revision !== before.revision + 1) return false;
  const beforeById = new Map(before.tasks.map(task => [task.id, task]));
  const afterById = new Map(after.tasks.map(task => [task.id, task]));
  for (const previous of before.tasks) {
    if (action.kind !== 'create' && previous.id === action.id) continue;
    const current = afterById.get(previous.id);
    if (!current || !sameTask(previous, current)) return false;
  }
  if (action.kind === 'create') {
    return after.tasks.length === before.tasks.length + 1 && after.tasks.some(task =>
      !beforeById.has(task.id) && samePlan(task.plan, action.plan) &&
      !task.paused && task.nextAt === action.plan.startsAt && task.unreadAt === null);
  }
  const previous = beforeById.get(action.id);
  if (!previous) return false;
  const task = afterById.get(action.id);
  if (action.kind === 'remove') return !task && after.tasks.length === before.tasks.length - 1;
  if (!task || after.tasks.length !== before.tasks.length) return false;
  if (action.kind === 'dismiss') {
    return previous.unreadAt === action.dueAt && task.unreadAt === null &&
      samePlan(task.plan, previous.plan) && task.paused === previous.paused && task.nextAt === previous.nextAt;
  }
  if (action.kind === 'setPaused') {
    if (previous.nextAt === null || previous.paused === action.paused || task.paused !== action.paused ||
        !samePlan(task.plan, previous.plan) || task.unreadAt !== previous.unreadAt) return false;
    return action.paused || previous.plan.repeat === 'once'
      ? task.nextAt === previous.nextAt : task.nextAt === null || task.nextAt >= previous.nextAt;
  }
  return task.paused === previous.paused && samePlan(task.plan, action.plan) &&
    task.nextAt === action.plan.startsAt && task.unreadAt === null;
}

export function parseUtcMinute(value: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/u.test(value)) return null;
  const time = Date.parse(value + ':00Z') / 1000;
  return minute(time) && utcInput(time) === value ? time : null;
}

export function utcInput(time: number): string {
  return new Date(time * 1000).toISOString().slice(0, 16);
}

export function formatUtcMinute(time: number): string {
  return utcInput(time).replace('T', ' ') + ' UTC';
}
