import { useEffect, useState } from 'react';
import type { Bridge, ReleaseCheckSnapshot } from './types';

const statusText: Record<ReleaseCheckSnapshot['latestCheck'], string> = {
  not_checked: 'No release check has completed in this session.',
  no_newer_installer: 'The last check found no qualifying newer stable Windows installer.',
  newer_installer_observed: 'The last check found a qualifying newer stable Windows installer.',
  unavailable: 'The release check was unavailable. A newer installer may still exist.',
};

export function validReleaseCheckStatus(value: unknown): value is ReleaseCheckSnapshot {
  if (!value || typeof value !== 'object' || Array.isArray(value) ||
      Object.keys(value).sort().join('|') !== 'deadlineUnix|latestCheck|protocolVersion') return false;
  const { protocolVersion, latestCheck, deadlineUnix } = value as Record<string, unknown>;
  return protocolVersion === 1 && typeof latestCheck === 'string' &&
    Object.hasOwn(statusText, latestCheck) &&
    (deadlineUnix === null
      ? latestCheck !== 'newer_installer_observed'
      : typeof deadlineUnix === 'number' && Number.isSafeInteger(deadlineUnix) &&
        deadlineUnix > 0 && deadlineUnix <= 8_640_000_000_000);
}

export function ReleaseCheckStatus({ bridge }: { bridge: Bridge }) {
  const [read, setRead] = useState(0);
  const [response, setResponse] = useState<{ source: Bridge; read: number; status: ReleaseCheckSnapshot | null }>();
  const result = response?.source === bridge && response.read === read ? response : undefined;
  const supported = Boolean(bridge.getReleaseCheckStatus);
  useEffect(() => {
    if (!bridge.getReleaseCheckStatus) return;
    let active = true;
    void Promise.resolve().then(() => active ? bridge.getReleaseCheckStatus?.() : undefined).then((value: unknown) => {
      if (active) setResponse({ source: bridge, read, status: validReleaseCheckStatus(value) ? value : null });
    }).catch(() => {
      if (active) setResponse({ source: bridge, read, status: null });
    });
    return () => { active = false; };
  }, [bridge, read]);

  const status = result?.status;
  return <section aria-label="Windows release check">
    <h3>Windows release check</h3>
    <p role="status">{!supported ? 'Local release status is unavailable from this host.'
      : !result ? 'Reading local release status…'
      : status ? statusText[status.latestCheck] : 'The local release status could not be verified.'}</p>
    {status?.deadlineUnix != null && <p>Previously confirmed expiry (UTC): <time
      dateTime={new Date(status.deadlineUnix * 1000).toISOString()}>
      {new Date(status.deadlineUnix * 1000).toISOString().replace('T', ' ').replace('.000Z', '')}</time>.</p>}
    <p>This view does not contact GitHub, download or install updates.</p>
    <button className="secondary-action" type="button" disabled={!supported || !result}
      onClick={() => setRead(current => current + 1)}>Read local release status</button>
  </section>;
}
