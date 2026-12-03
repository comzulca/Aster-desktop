import { useId } from 'react';
import type { AppStatus } from './types';
import { formatGbp } from './policy';
import './usage-status.css';

const percentage = new Intl.NumberFormat('en-GB', { maximumFractionDigits: 2 });
const londonTime = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'Europe/London', dateStyle: 'medium', timeStyle: 'short',
});

function asPercent(amount: bigint, limit: bigint) {
  // Use integer arithmetic and round down: spent just below the cap must
  // never be shown as 100%. Only the host decides whether sending is blocked.
  return Number((amount < limit ? amount : limit) * 10_000n / limit) / 100;
}

function UsageMeter({ label, amount, limit, suffix, tone }: {
  label: string; amount: bigint; limit: bigint; suffix: 'used' | 'left'; tone: string;
}) {
  const percent = asPercent(amount, limit);
  const message = (percent === 0 && amount > 0 ? 'Less than 0.01%' : percentage.format(percent) + '%') + ' ' + suffix;
  return <div className="usage-meter" data-tone={tone}>
    <div className="usage-meter-heading">
      <strong>{label}</strong><span>{message}</span>
    </div>
    <progress max={100} value={percent} aria-label={label} aria-valuetext={message}/>
    <span className="usage-meter-amount">{formatGbp(amount.toString())} of {formatGbp(limit.toString())}</span>
  </div>;
}

/** Read-only projection of the native budget snapshot; it never estimates,
 * changes or unlocks spending, and opening this panel sends no provider call. */
export function UsageStatus({ budget }: { budget?: AppStatus['budget'] }) {
  const limit = budget?.monthlyPolicy ? BigInt(budget.limitNanoGbp) : 0n;
  const titleId = useId();
  const reset = budget?.period != null && budget.monthResetsAt != null ? budget.monthResetsAt * 1000 : null;
  return <section className="settings-section usage-status" aria-labelledby={titleId}>
    <h3 id={titleId}>Monthly usage</h3>
    <p>Aster's local spending limit. This does not include activity outside Aster or show your provider balance.</p>
    {!budget || reset === null ? <p>Current monthly usage is unavailable.</p>
      : limit === 0n ? <p>No monthly limit is set. Set one in Monthly spending policy.</p>
      : <>
        <div className="usage-summary">
          <UsageMeter label="Settled spending" amount={BigInt(budget.spentNanoGbp)} limit={limit} suffix="used"
            tone={budget.limitReached || budget.warningLevel === 2 ? 'critical' : budget.warningLevel === 1 ? 'warning' : 'calm'}/>
          <UsageMeter label="Available after reservations" amount={BigInt(budget.remainingNanoGbp)} limit={limit}
            suffix="left" tone="calm"/>
          <p>Resets {londonTime.format(reset)} (London time).</p>
          {BigInt(budget.reservedNanoGbp) > 0n && <p>{formatGbp(budget.reservedNanoGbp)} reserved for pending requests.</p>}
        </div>
        {budget.limitReached ? <p className="usage-limit-state" role="status">Monthly limit reached. New provider calls are blocked until at least the next London calendar month.</p>
          : budget.warningLevel > 0 && <p className="usage-limit-state" role="status">{budget.warningLevel === 2 ? 'Second' : 'First'} monthly spending warning.</p>}
      </>}
    {budget?.requiresReconciliation && <p>Spending requires review. Available funds shown here do not override the host's restrictions.</p>}
  </section>;
}
