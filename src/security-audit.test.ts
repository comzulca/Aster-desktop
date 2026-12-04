import { describe, expect, it } from 'vitest';
import { buildAuditReports, maximumAuditRecordLength, reviewAuditExcerpt, sampleAuditRecord } from './security-audit';

const fixture = () => JSON.parse(sampleAuditRecord);
const reports = (data: unknown) => buildAuditReports(JSON.stringify(data));

describe('local defensive audit record', () => {
  it('separates coverage gaps, verdicts and bounded structured results', () => {
    const result = buildAuditReports(sampleAuditRecord);
    expect(result.summary).toContain('needs_validation: 1');
    expect(result.summary).toContain('not its source claims');
    expect(result.details).toContain('Recorded review: Not recorded');
    expect(result.unresolved).toContain('U001 (partial)');
    expect(JSON.parse(result.json)).toEqual(fixture());
  });

  it('denies missing evidence, duplicate IDs, unknown fields and out-of-scope findings', () => {
    const missing = fixture(); missing.units[0].state = 'reviewed'; missing.units[0].evidence = '';
    expect(() => reports(missing)).toThrow(/Coverage row/);
    const repeated = fixture(); repeated.units.push(repeated.units[0]);
    expect(() => reports(repeated)).toThrow(/duplicate ID/);
    const extra = fixture(); extra.findings[0].command = 'should never be interpreted';
    expect(() => reports(extra)).toThrow(/Finding row/);
    const outside = fixture(); outside.units[0].state = 'out-of-scope';
    expect(() => reports(outside)).toThrow(/eligible coverage/);
    const unknown = fixture(); unknown.findings[0].unit = 'U999';
    expect(() => reports(unknown)).toThrow(/eligible coverage/);
  });

  it('will not claim confirmation from the same recorded reviewer or without evidence', () => {
    const data = fixture();
    const f = data.findings[0]; f.verdict = 'confirmed'; f.severity = 'medium'; f.verification = 'Synthetic independent evidence.';
    f.reviewer = '  SYNTHETIC REVIEWER A ';
    expect(() => reports(data)).toThrow(/separate recorded review/);
    f.reviewer = 'Synthetic reviewer B'; f.source = '';
    expect(() => reports(data)).toThrow(/need source/);
    f.source = 'tests/check.ts:20';
    expect(reports(data).summary).toContain('confirmed: 1');
    f.verdict = 'needs_validation';
    expect(() => reports(data)).toThrow(/cannot have severity/);
  });

  it('rejects a shortened revision or oversized record and keeps markup inert', () => {
    expect(() => buildAuditReports(' '.repeat(maximumAuditRecordLength) + '{}')).toThrow(/size limit/);
    const data = fixture(); data.revision = '1234';
    expect(() => reports(data)).toThrow(/full revision/);
    data.revision = 'a'.repeat(40); data.findings[0].observation = '<b>Untrusted title</b>';
    expect(reports(data).details).not.toContain('<b>');
    expect(reports(data).details).toContain('Untrusted title');
  });
});

it('returns defensive leads without copying input, skips prose comments and bounds the result', () => {
  const source = ['// eval(ignored)', 'target.innerHTML = privateValue;', 'const implementation = new Function(input);',
    'https.danger_accept_invalid_certs(true);', '"withGlobalTauri": true'].join('\n');
  const result = reviewAuditExcerpt(source);
  expect(result.flags.map(({ line, rule }) => [line, rule])).toEqual([
    [2, 'AUD-TEXT-01'], [3, 'AUD-CODE-01'], [4, 'AUD-TLS-01'], [5, 'AUD-IPC-01']]);
  expect(JSON.stringify(result)).not.toContain('privateValue');
  expect(reviewAuditExcerpt('drawLabel("text");').flags).toHaveLength(0);
  expect(reviewAuditExcerpt('target.innerHTML = source;\n'.repeat(41))).toMatchObject({ truncated: true });
});
