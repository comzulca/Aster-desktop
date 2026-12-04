import { documentSpans, layoutDocument } from './document-draft';
import type { DocumentDraft, DocumentLayout, DocumentSpan } from './document-draft';

type Runs = DocumentSpan[];
type WordBlock =
  | { kind: 'paragraph'; runs: Runs }
  | { kind: 'heading'; level: 2 | 3; runs: Runs }
  | { kind: 'list'; ordered: boolean; start: number; items: Runs[] }
  | { kind: 'table'; headers: Runs[]; alignments: ('left' | 'centre' | 'right')[]; rows: Runs[][] };

export type WordExport = Omit<DocumentLayout, 'blocks'> & { version: 1; blocks: WordBlock[] };

export function layoutWord(draft: DocumentDraft): ReturnType<typeof layoutDocument> {
  const xmlInvalid = /[\uD800-\uDFFF\uFFFE\uFFFF]/u;
  if ([draft.title, draft.subtitle, draft.author, draft.body].some(value => xmlInvalid.test(value))) {
    return { ok: false, error: 'Remove unsupported Unicode characters and update the preview.' };
  }
  return layoutDocument(draft);
}

export function wordExport({ blocks, ...layout }: DocumentLayout): WordExport {
  return {
    version: 1,
    ...layout,
    blocks: blocks.map(block => {
      switch (block.kind) {
        case 'paragraph':
          return { kind: block.kind, runs: documentSpans(block.text) };
        case 'heading':
          return { kind: block.kind, level: block.level, runs: documentSpans(block.text) };
        case 'list':
          return { ...block, items: block.items.map(documentSpans) };
        case 'table':
          return {
            kind: block.kind, alignments: block.alignments, headers: block.headers.map(documentSpans),
            rows: block.rows.map(row => row.map(documentSpans)),
          };
      }
    }),
  };
}
