export const DOCUMENT_LIMITS = {
  title: 160, subtitle: 240, author: 120, body: 32_000, lines: 600,
  blocks: 200, heading: 180, columns: 6, rows: 150, cell: 160,
} as const;

export interface DocumentDraft {
  title: string;
  subtitle: string;
  author: string;
  paper: 'a4' | 'letter';
  theme: 'report' | 'brief';
  body: string;
}

type Alignment = 'left' | 'centre' | 'right';
export type DocumentBlock =
  | { kind: 'paragraph'; text: string }
  | { kind: 'heading'; level: 2 | 3; text: string }
  | { kind: 'list'; ordered: boolean; start: number; items: string[] }
  | { kind: 'table'; headers: string[]; alignments: Alignment[]; rows: string[][] };

export interface DocumentLayout extends Omit<DocumentDraft, 'body'> {
  blocks: DocumentBlock[];
}

type ParseResult = { ok: true; document: DocumentLayout } | { ok: false; error: string };

const inlineControls = /[\u0000-\u001f\u007f-\u009f]/;
const bodyControls = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/;
const heading = /^(#{1,3})[ \t]+(.+)$/;
const bullet = /^([-*]|[1-9][0-9]{0,2}\.)[ \t]+(.+)$/;
const separator = /^:?-{3,}:?$/;

function tableCells(line: string): string[] | null {
  const cells: string[] = [];
  let cell = '';
  let closed = false;
  for (let index = 1; index < line.length; index++) {
    const value = line[index];
    if (value === '\\' && (line[index + 1] === '|' || line[index + 1] === '\\')) {
      cell += line[++index];
    } else if (value === '|') {
      cells.push(cell.trim());
      cell = '';
      closed = index === line.length - 1;
    } else {
      cell += value;
    }
  }
  return closed && cells.length <= DOCUMENT_LIMITS.columns && cells.every(value => value.length <= DOCUMENT_LIMITS.cell)
    ? cells
    : null;
}

function startsBlock(line: string) {
  return line.startsWith('|') || heading.test(line) || bullet.test(line);
}

function lineError(lineIndex: number, message: string): ParseResult {
  return { ok: false, error: `Line ${lineIndex + 1}. ${message}` };
}

export function layoutDocument(draft: DocumentDraft): ParseResult {
  const title = draft.title.trim();
  const subtitle = draft.subtitle.trim();
  const author = draft.author.trim();
  if (!title) return { ok: false, error: 'Enter a document title.' };
  if (draft.title.length > DOCUMENT_LIMITS.title || draft.subtitle.length > DOCUMENT_LIMITS.subtitle ||
    draft.author.length > DOCUMENT_LIMITS.author || [draft.title, draft.subtitle, draft.author].some(value => inlineControls.test(value))) {
    return { ok: false, error: 'Keep the title, subtitle and author within their character limits and on one line.' };
  }
  if (draft.body.length > DOCUMENT_LIMITS.body || bodyControls.test(draft.body)) {
    return { ok: false, error: 'Use up to 32,000 characters of plain document text.' };
  }
  const lines = draft.body.replace(/\r\n?/g, '\n').split('\n').map(line => line.trim());
  if (!lines.some(Boolean)) return { ok: false, error: 'Enter the document content.' };
  if (lines.length > DOCUMENT_LIMITS.lines) return { ok: false, error: 'Use up to 600 lines of content.' };

  const blocks: DocumentBlock[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line) { index++; continue; }
    if (blocks.length >= DOCUMENT_LIMITS.blocks) return lineError(index, 'The document has more than 200 sections or text blocks.');
    if (line.startsWith('|')) {
      const headers = tableCells(line);
      const next = lines[index + 1];
      const dividers = next?.startsWith('|') ? tableCells(next) : null;
      if (!headers || headers.some(value => !value) || !dividers ||
        dividers.length !== headers.length || dividers.some(value => !separator.test(value))) {
        return lineError(index, 'A table needs one to six named columns and a matching divider row.');
      }
      const alignments = dividers.map((value): Alignment =>
        value.endsWith(':') ? value.startsWith(':') ? 'centre' : 'right' : 'left');
      const rows: string[][] = [];
      index += 2;
      while (lines[index]?.startsWith('|')) {
        const cells = tableCells(lines[index]);
        if (!cells || cells.length !== headers.length || rows.length >= DOCUMENT_LIMITS.rows) {
          return lineError(index, 'Use the same number of cells in every row, with at most 160 characters per cell and 150 rows.');
        }
        rows.push(cells);
        index++;
      }
      blocks.push({ kind: 'table', headers, alignments, rows });
      continue;
    }
    const header = heading.exec(line);
    if (header) {
      if (header[2].length > DOCUMENT_LIMITS.heading) return lineError(index, 'Keep the heading within 180 characters.');
      blocks.push({ kind: 'heading', level: header[1].length === 3 ? 3 : 2, text: header[2] });
      index++;
      continue;
    }
    const first = bullet.exec(line);
    if (first) {
      const ordered = first[1].endsWith('.');
      const items: string[] = [];
      let match: RegExpExecArray | null = first;
      while (match && match[1].endsWith('.') === ordered) {
        items.push(match[2]);
        index++;
        match = bullet.exec(lines[index] ?? '');
      }
      blocks.push({ kind: 'list', ordered, start: ordered ? Number.parseInt(first[1], 10) : 1, items });
      continue;
    }
    const paragraph = [line];
    index++;
    while (lines[index] && !startsBlock(lines[index])) paragraph.push(lines[index++]);
    blocks.push({ kind: 'paragraph', text: paragraph.join(' ') });
  }
  return { ok: true, document: { title, subtitle, author, paper: draft.paper, theme: draft.theme, blocks } };
}

export type DocumentSpan = { kind: 'text' | 'bold' | 'code'; text: string };

export function documentSpans(text: string): DocumentSpan[] {
  const spans: DocumentSpan[] = [];
  let offset = 0;
  for (const match of text.matchAll(/\*\*([^*]+)\*\*|`([^`]+)`/g)) {
    if (match.index > offset) spans.push({ kind: 'text', text: text.slice(offset, match.index) });
    spans.push({ kind: match[1] ? 'bold' : 'code', text: match[1] ?? match[2] });
    offset = match.index + match[0].length;
  }
  if (offset < text.length) spans.push({ kind: 'text', text: text.slice(offset) });
  return spans;
}
