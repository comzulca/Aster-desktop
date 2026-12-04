import { useEffect, useState } from 'react';
import instructions from './skills/aster-security-audit/SKILL.md?raw';
import { buildAuditReports, maximumAuditExcerptLength, maximumAuditRecordLength, reviewAuditExcerpt, sampleAuditRecord } from './security-audit';
import licence from './skills/aster-security-audit/Cloudflare-LICENSE.txt?raw';
import './security-audit.css';

const name = 'Aster_security_audit';
const description = 'Review source, trust boundaries, build provenance and regression evidence.';
const guide = instructions.replace(/^---\n[\s\S]*?\n---\n\n/, '');

export function matchesSecurityAudit(query: string): boolean {
  return (name + ' ' + description).toLocaleLowerCase('en-GB').replaceAll('_', ' ')
    .includes(query.replaceAll('_', ' '));
}

// Delivered as inert bundled text; this component has no Bridge or host tools.
export function AsterSecurityAudit({ locked }: { locked: boolean }) {
  const [open, setOpen] = useState(false);
  const [record, setRecord] = useState('');
  const [error, setError] = useState('');
  const [reports, setReports] = useState<ReturnType<typeof buildAuditReports> | null>(null);
  const [view, setView] = useState<keyof ReturnType<typeof buildAuditReports>>('summary');
  const [source, setSource] = useState('');
  const [checks, setChecks] = useState<ReturnType<typeof reviewAuditExcerpt> | null>(null);
  function clear() {
    replaceRecord(''); setSource(''); setChecks(null);
  }
  function replaceRecord(value: string) {
    setRecord(value); setReports(null); setError('');
  }
  function validate() {
    try { setReports(buildAuditReports(record)); setView('summary'); setError(''); }
    catch (cause) { setReports(null); setError(cause instanceof Error ? cause.message : 'The record could not be validated.'); }
  }
  useEffect(() => {
    if (locked) { setOpen(false); setRecord(''); setReports(null); setError(''); setSource(''); setChecks(null); }
  }, [locked]);
  return <li className="package-card">
    <span className="package-emblem" aria-hidden="true">◇</span>
    <div className="package-copy">
      <strong>{name}</strong>
      <p>{description}</p>
      <small>Local defensive audit workspace. No code execution, account access or model calls.</small>
      {open && !locked && <section id="aster-security-audit-guide" aria-label="Aster security audit instructions" className="audit-workspace">
        <details><summary>Defensive audit guide</summary>
          <label>Defensive audit guide<textarea readOnly rows={12} value={guide}/></label>
        </details>
        <details><summary>Check a source excerpt locally</summary>
          <p>This limited scan flags lines for human review, not confirmed defects. It does not run source or access a repository.</p>
          <label>Source excerpt<textarea rows={7} autoComplete="off" spellCheck={false} maxLength={maximumAuditExcerptLength}
            value={source} onChange={event => { setSource(event.target.value); setChecks(null); }}/></label>
          <button type="button" className="secondary-action" disabled={!source.trim() || source.length > maximumAuditExcerptLength}
            onClick={() => { setChecks(reviewAuditExcerpt(source)); setSource(''); }}>Check excerpt</button>
          {checks && <>
            <p role="status">{checks.flags.length ? 'Review these leads in context. No defect is confirmed.' : 'No matches for these rules. Other risks were not assessed.'}
              {checks.truncated && ' Only the first 40 leads are shown.'}</p>
            {checks.flags.length > 0 && <ul aria-label="Defensive review leads">{checks.flags.map(flag =>
              <li key={flag.rule + ':' + flag.line}>Line {flag.line} · {flag.rule}: {flag.control}</li>)}</ul>}
          </>}
        </details>
        <p>Enter a revision-bound coverage ledger and findings. Aster checks their structure and prepares reports without running tests, verifying evidence, or sending data. Review is recorded by people; do not paste credentials or report contents into chat. Nothing is saved by this workspace.</p>
        <button type="button" className="secondary-action" disabled={record.length > 0} onClick={() => replaceRecord(sampleAuditRecord)}>Load synthetic example</button>
        <label>Audit record JSON<textarea rows={10} autoComplete="off" spellCheck={false} maxLength={maximumAuditRecordLength} value={record} onChange={event => replaceRecord(event.target.value)}/></label>
        <button type="button" className="secondary-action" onClick={validate} disabled={!record.trim()}>Validate audit record</button>
        {error && <p role="alert">{error}</p>}
        {reports && <>
          <p role="status">Record structure validated. Evidence and reviewer identity have not been independently verified.</p>
          <label>Audit output<select value={view} onChange={event => {
            const selected = event.target.value;
            if (selected === 'summary' || selected === 'details' || selected === 'unresolved' || selected === 'json') setView(selected);
          }}>
            <option value="summary">Summary (Markdown)</option>
            <option value="details">Finding details (Markdown)</option>
            <option value="unresolved">Unresolved evidence (Markdown)</option>
            <option value="json">Verified structure (JSON)</option>
          </select></label>
          <label>Audit report<textarea readOnly rows={12} value={reports[view]}/></label>
        </>}
        <details><summary>Cloudflare attribution and MIT licence</summary>
          <p>Defensive adaptation of Cloudflare’s security-audit-skill. No upstream code or scripts are executed.</p>
          <label>Cloudflare MIT licence<textarea readOnly rows={8} value={licence}/></label>
        </details>
      </section>}
    </div>
    <button type="button" className="secondary-action" disabled={locked} aria-expanded={open}
      aria-controls={open ? 'aster-security-audit-guide' : undefined}
      onClick={() => { if (open) clear(); setOpen(!open); }}>{open ? 'Close' : 'View'} {name}</button>
  </li>;
}
