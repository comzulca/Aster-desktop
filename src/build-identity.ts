export type EngineeringBuildKind = 'unsigned-engineering-build' | 'unsigned-engineering-candidate';

export type BuildIdentity =
  | Readonly<{ kind: EngineeringBuildKind; revision: string }>
  | Readonly<{ kind: 'development'; revision: null }>;

export function buildIdentityFrom(revision: unknown, kind: unknown): BuildIdentity {
  if (revision === undefined && kind === undefined) return { kind: 'development', revision: null };
  if (typeof revision !== 'string' || revision.length !== 40 || /[^a-f0-9]/.test(revision) ||
      (kind !== 'unsigned-engineering-build' && kind !== 'unsigned-engineering-candidate')) {
    throw new Error('Invalid Aster engineering build identity');
  }
  return { kind, revision };
}
