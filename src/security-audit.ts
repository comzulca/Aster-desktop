// Local defensive review records. Untrusted input is data only, including all
// source references and prose. This module has no filesystem, shell or network.
const LIMIT = 48_000;
const MAX_UNITS = 40;
const MAX_FINDINGS = 40;
const states = ['reviewed', 'partial', 'unavailable', 'out-of-scope'] as const;
const verdicts = ['confirmed', 'needs_validation', 'rejected'] as const;
const severities = ['low', 'medium', 'high', 'critical'] as const;
type State = typeof states[number];
type Verdict = typeof verdicts[number];
type Severity = typeof severities[number];
type Unit = { id: string; boundary: string; owner: string; control: string; state: State; evidence: string; gap: string };
type Finding = { id: string; unit: string; verdict: Verdict; source: string; observation: string; counterevidence: string; next: string; severity: Severity | null; author: string; reviewer: string; verification: string };
type Ledger = { schemaVersion: 1; repository: string; revision: string; scope: string; units: Unit[]; findings: Finding[] };

function keys(value: unknown, names: readonly string[]): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value) &&
    Object.keys(value).length === names.length && names.every(key => Object.hasOwn(value, key));
}
function field(value: unknown, max = 600): value is string {
  return typeof value === 'string' && value.length <= max && !/[\u0000-\u001f\u007f-\u009f\u2028\u2029\u202a-\u202e\u2066-\u2069]/u.test(value);
}
function filled(value: unknown, max?: number): value is string {
  return field(value, max) && value.trim().length > 0;
}
function id(value: unknown, prefix: 'U' | 'F'): value is string {
  return typeof value === 'string' && value.length === 4 && value[0] === prefix && /^\d{3}$/u.test(value.slice(1));
}
function member<T extends string>(values: readonly T[], value: unknown): value is T {
  return values.some(entry => entry === value);
}
function unit(value: unknown): value is Unit {
  return keys(value, ['id','boundary','owner','control','state','evidence','gap']) &&
    id(value.id, 'U') && filled(value.boundary) && filled(value.owner, 80) && filled(value.control) &&
    member(states, value.state) && field(value.evidence) && field(value.gap) &&
    (value.state === 'reviewed' ? filled(value.evidence) && value.gap === '' : filled(value.gap));
}
function label(value: string) { return value.normalize('NFKC').trim().toLocaleLowerCase('en-GB'); }
function finding(value: unknown): value is Finding {
  if (!keys(value, ['id','unit','verdict','source','observation','counterevidence','next','severity','author','reviewer','verification']) ||
      !id(value.id, 'F') || !id(value.unit, 'U') || !member(verdicts, value.verdict) ||
      !field(value.source) || !filled(value.observation) || !filled(value.counterevidence) || !filled(value.next) ||
      !filled(value.author, 80) || !field(value.reviewer, 80) || !field(value.verification)) return false;
  if (value.reviewer.trim() || value.verification.trim()) {
    if (!filled(value.reviewer, 80) || !filled(value.verification) || label(value.reviewer) === label(value.author)) return false;
  }
  if (value.verdict === 'confirmed') return filled(value.source) && member(severities, value.severity) && filled(value.verification);
  return value.severity === null;
}

export const maximumAuditRecordLength = LIMIT;
export const sampleAuditRecord = JSON.stringify({
  schemaVersion: 1, repository: 'example/desktop', revision: '0000000000000000000000000000000000000001',
  scope: 'Synthetic release provenance: verify source identity before trusting a package.',
  units: [{ id: 'U001', boundary: 'CI receipt → installer verification', owner: 'Release engineering',
    control: 'Check the receipt against this repository and exact revision.', state: 'partial',
    evidence: 'A receipt exists for a different repository.', gap: 'The exact installer receipt is unavailable.' }],
  findings: [{ id: 'F001', unit: 'U001', verdict: 'needs_validation', source: 'docs/engineering.md:12',
    observation: 'The supplied receipt identifies another repository.', counterevidence: 'It does not identify this package.',
    next: 'Does a receipt for this repository match the revision and installer digest?',
    severity: null, author: 'Synthetic reviewer A', reviewer: '', verification: '' }],
} satisfies Ledger, null, 2);

export function buildAuditReports(input: string) {
  if (!input.trim() || input.length > LIMIT) throw new Error('The audit record is empty or exceeds the local size limit.');
  let record: unknown;
  try { record = JSON.parse(input); } catch { throw new Error('Enter valid JSON. The example shows the required fields.'); }
  if (!keys(record, ['schemaVersion','repository','revision','scope','units','findings']) ||
      record.schemaVersion !== 1 || !filled(record.repository, 160) ||
      typeof record.revision !== 'string' || record.revision.length !== 40 || !/^[a-f0-9]{40}$/u.test(record.revision) ||
      !filled(record.scope) || !Array.isArray(record.units) || record.units.length === 0 || record.units.length > MAX_UNITS ||
      !Array.isArray(record.findings) || record.findings.length > MAX_FINDINGS)
    throw new Error('Specify a repository, full revision, scope and up to 40 coverage units and 40 findings.');
  const units = new Map<string, Unit>();
  for (const [index, entry] of record.units.entries()) {
    if (!unit(entry) || units.has(entry.id)) throw new Error(`Coverage row ${index + 1} is invalid or has a duplicate ID. Reviewed rows need evidence; other states need a gap or reason.`);
    units.set(entry.id, entry);
  }
  const findings = new Map<string, Finding>();
  for (const [index, entry] of record.findings.entries()) {
    if (!finding(entry) || findings.has(entry.id)) throw new Error(`Finding row ${index + 1} is invalid or duplicated. Confirmed findings need source, severity and a separate recorded review; other verdicts cannot have severity.`);
    const related = units.get(entry.unit);
    if (!related || related.state === 'out-of-scope' || related.state === 'unavailable' && entry.verdict !== 'needs_validation')
      throw new Error(`Finding row ${index + 1} lacks an eligible coverage unit.`);
    findings.set(entry.id, entry);
  }
  const list = [...findings.values()];
  const unresolved = list.filter(x => x.verdict === 'needs_validation');
  const unreviewed = [...units.values()].filter(x => x.state !== 'reviewed');
  // Escape Markdown operators, including raw HTML chars. Never interpret
  // supplied links or rendered code. JSON remains an inert, explicit output.
  const plain = (value: string) => value.replace(/[\\`*_{}\[\]()<>#+.!|~=-]/g, c => '\\' + c);
  const header = `Repository: ${plain(record.repository)}\nRevision: ${record.revision}\nScope: ${plain(record.scope)}\n`;
  const coverage = states.map(state => `- ${state}: ${[...units.values()].filter(x => x.state === state).length}`);
  const tallies = verdicts.map(verdict => `- ${verdict}: ${list.filter(x => x.verdict === verdict).length}`);
  return {
    summary: ['# Defensive audit summary', '', header, '## Coverage', ...coverage, '', '## Findings', ...tallies, '',
      'This report validates the record’s structure, not its source claims or reviewer independence. An empty findings list is not a safety clearance.'].join('\n'),
    details: ['# Findings detail', '', header, ...list.flatMap(x => [`## ${x.id}: ${x.verdict}`, `Coverage: ${x.unit}`,
      `Source: ${plain(x.source || 'Not supplied')}`, `Observation: ${plain(x.observation)}`, `Counterevidence: ${plain(x.counterevidence)}`,
      `Remediation or closing check: ${plain(x.next)}`, ...(x.severity ? [`Severity: ${x.severity}`] : []),
      `Author: ${plain(x.author)}`, `Recorded review: ${x.reviewer ? plain(x.reviewer + ' — ' + x.verification) : 'Not recorded'}`, ''])].join('\n'),
    unresolved: ['# Needs validation', '', header, '## Coverage gaps',
      ...unreviewed.map(x => `- ${x.id} (${x.state}): ${plain(x.gap)}`), '', '## Open questions',
      ...unresolved.map(x => `- ${x.id} (${x.unit}): ${plain(x.next)}`)].join('\n'),
    json: JSON.stringify({ schemaVersion: 1, repository: record.repository, revision: record.revision,
      scope: record.scope, units: [...units.values()], findings: list } satisfies Ledger, null, 2),
  };
}

const sourceLimit = 32_000;
export const maximumAuditExcerptLength = sourceLimit;
const rules = [
  { id: 'AUD-TEXT-01', pattern: /\bdangerouslySetInnerHTML\b|\.innerHTML\s*=/u, control: 'Check that content is rendered as text or goes through a reviewed sanitisation boundary.' },
  { id: 'AUD-CODE-01', pattern: /\b(?:eval\s*\(|new\s+Function\s*\()/u, control: 'Check that supplied data cannot reach runtime code evaluation.' },
  { id: 'AUD-TLS-01', pattern: /\bdanger_accept_invalid_(?:certs|hostnames)\s*\(\s*true\s*\)/u, control: 'Preserve certificate and hostname verification on every live HTTPS route.' },
  { id: 'AUD-IPC-01', pattern: /\b(?:withGlobalTauri|dangerousDisableAssetCspModification)\s*["']?\s*:\s*true\b/u, control: 'Check that the renderer keeps its narrow host interface and its content security policy.' },
] as const;

export function reviewAuditExcerpt(source: string) {
  if (!source.trim() || source.length > sourceLimit) throw new Error('Enter a nonempty source excerpt within the local size limit.');
  const flags: { rule: string; line: number; control: string }[] = [];
  const lines = source.split(/\r\n|\n|\r/u);
  for (const [index, line] of lines.entries()) {
    // Ignore obvious prose comments; no language parser or cross-line tracing
    // is implied. Never return or store the matched source bytes.
    if (/^\s*(?:\/\/|\/\*|\*|#)/u.test(line)) continue;
    for (const rule of rules) {
      if (!rule.pattern.test(line)) continue;
      if (flags.length === 40) return { flags, truncated: true };
      flags.push({ rule: rule.id, line: index + 1, control: rule.control });
    }
  }
  return { flags, truncated: false };
}
