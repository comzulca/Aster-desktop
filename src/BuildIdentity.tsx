import packageInfo from '../package.json';
import type { BuildIdentity as Identity } from './build-identity';

declare const __ASTER_BUILD_IDENTITY__: Identity;

export function BuildIdentity() {
  const { kind, revision } = __ASTER_BUILD_IDENTITY__;
  const buildType = kind === 'unsigned-engineering-build' ? 'Unsigned engineering build'
    : kind === 'unsigned-engineering-candidate' ? 'Unsigned engineering PR candidate'
    : 'Development build (not a verified engineering package)';
  return <>
    <p>Aster Desktop v{packageInfo.version.replace('+', '.')}</p>
    <p>Build type: {buildType}</p>
    <p>Source commit: {revision ? <code>{revision}</code> : 'Not recorded'}</p>
  </>;
}
