import { expect, it } from 'vitest';

// Extensionless TypeScript imports must resolve the same way on Linux and Windows.
function ambiguousNames(paths: string[]): string[][] {
  const byStem = new Map<string, string[]>();
  for (const path of paths) {
    const stem = path.replace(/\.(?:ts|tsx)$/i, '').toLowerCase();
    const files = byStem.get(stem) ?? [];
    files.push(path);
    byStem.set(stem, files);
  }
  return [...byStem.values()].filter(files => files.length > 1);
}

it('rejects a component and a helper with the same case-insensitive module name', () => {
  expect(ambiguousNames(['./Mail.tsx', './mail.ts', './other/mail.ts'])).toEqual([
    ['./Mail.tsx', './mail.ts'],
  ]);
});

it('keeps source module names unambiguous on Windows', () => {
  const paths = Object.keys(import.meta.glob('./**/*.{ts,tsx}'));
  expect(paths).toContain('./gmail.ts');
  expect(ambiguousNames(paths)).toEqual([]);
});
