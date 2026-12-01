import { useRef, useState } from 'react';
import type { Bridge, BlenderResult } from './types';

function isPreview(value: unknown): value is BlenderResult {
  if (!value || typeof value !== 'object') return false;
  const p = value as Partial<BlenderResult>;
  return Object.keys(p).length === 2 && typeof p.installation === 'string' &&
    ['Blender 4.5', 'Blender 5.2', 'Blender 5.3'].includes(p.installation) &&
    typeof p.pngBase64 === 'string' && p.pngBase64.length <= 349528 &&
    p.pngBase64.startsWith('iVBORw0KGgo') && /^[A-Za-z0-9+/]+={0,2}$/.test(p.pngBase64);
}

const messages: Record<string, string> = {
  blender_missing: 'Install Blender 4.5, 5.2 or 5.3 using its standard Windows installer.',
  cancelled: 'Render cancelled.',
  blender_timeout: 'Blender reached the 90-second render limit.',
  native_dialog_busy: 'Finish the current Windows dialogue, then try again.',
};

export function BlenderPreview({ bridge, locked, onWorking }: {
  bridge: Bridge; locked: boolean; onWorking: (busy: boolean) => void;
}) {
  const [result, setResult] = useState<BlenderResult | null>(null);
  const [status, setStatus] = useState('');
  const working = useRef(false);
  const currentPreview = useRef<BlenderResult | null>(null);

  async function render() {
    if (working.current || locked || !bridge.renderBlenderPreview) return;
    working.current = true;
    onWorking(true);
    currentPreview.current = null;
    setResult(null);
    setStatus('Waiting for Windows approval and the local render…');
    try {
      const receipt: unknown = await bridge.renderBlenderPreview();
      if (!isPreview(receipt)) throw new Error('invalid_preview');
      currentPreview.current = receipt;
      setResult(receipt);
      setStatus('Checking the returned preview…');
    } catch (e) {
      const key = typeof e === 'string' ? e : '';
      setStatus(Object.hasOwn(messages, key) ? messages[key] : 'The local render could not be verified.');
    } finally {
      working.current = false;
      onWorking(false);
    }
  }

  return <section className="package-editor" aria-label="Local Blender">
    <h4>Blender</h4>
    <p>Render the factory scene locally with Cycles on the CPU. Your open project stays separate.</p>
    <button className="secondary-action" disabled={locked || !bridge.renderBlenderPreview}
      onClick={() => void render()}>Render test scene</button>
    <p role="status">{status}</p>
    {result && <img width={320} height={180} alt="Camera preview of the Blender factory scene"
      src={'data:image/png;base64,' + result.pngBase64}
      onLoad={() => {
        if (currentPreview.current === result) setStatus(result.installation + ' completed the test render.');
      }}
      onError={() => {
        if (currentPreview.current !== result) return;
        currentPreview.current = null;
        setResult(null);
        setStatus('The local render could not be verified.');
      }}/>}
  </section>;
}
