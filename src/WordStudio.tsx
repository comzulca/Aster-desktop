import { useLayoutEffect, useRef, useState } from 'react';
import { DocumentBlocks } from './DocumentBlocks';
import { DOCUMENT_LIMITS, layoutDocument } from './document-draft';
import type { DocumentDraft, DocumentLayout } from './document-draft';
import { layoutWord, wordExport } from './word-document';
import type { Bridge } from './types';
import instructions from './skills/word-studio/SKILL.md?raw';
import './word-studio.css';

export const WORD_STUDIO_NAME = 'Word Studio';
export const WORD_STUDIO_DESCRIPTION = 'Compose and lay out editable Word documents.';

const blank: DocumentDraft = { title: '', subtitle: '', author: '', paper: 'a4', theme: 'report', body: '' };
const guide = layoutDocument({ ...blank, title: 'Composition guide', body: instructions.split('\n---\n')[1] ?? '' });
const textFields = [
  ['title', 'Document title'], ['subtitle', 'Subtitle (optional)'], ['author', 'Author (optional)'],
] as const;

const errors: Record<string, string> = {
  word_file_exists: 'That filename is already in use. Export again and choose a new name.',
  word_destination_denied: 'Choose a new .docx file in a local Windows folder.',
  word_document_invalid: 'The document could not be exported. Check its content and update the preview.',
  word_export_unavailable: 'Word export requires the Aster Windows host.',
  native_review_unavailable: 'The Windows export review could not be opened.',
  native_review_expired: 'The export review expired. Export again to review the current document.',
  native_dialog_busy: 'Finish the open Windows dialogue before exporting.',
};

export function WordStudio({ bridge, locked, onClose }: {
  bridge: Pick<Bridge, 'exportWordDocument'>;
  locked: boolean;
  onClose: () => void;
}) {
  const firstField = useRef<HTMLInputElement>(null);
  const running = useRef(false);
  const [draft, setDraft] = useState<DocumentDraft>(blank);
  const [preview, setPreview] = useState<{ source: DocumentDraft; layout: DocumentLayout } | null>(null);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const exportDocument = bridge.exportWordDocument;
  const disabled = locked || exporting;
  const current = preview?.source === draft;

  useLayoutEffect(() => { firstField.current?.focus(); }, []);

  function update<K extends keyof DocumentDraft>(field: K, value: DocumentDraft[K]) {
    setError('');
    setNotice('');
    setDraft(previous => ({ ...previous, [field]: value }));
  }

  function prepare() {
    if (locked || running.current) return;
    setNotice('');
    const result = layoutWord(draft);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    setError('');
    setPreview({ source: draft, layout: result.document });
  }

  async function save() {
    if (locked || running.current || !current || !preview || !exportDocument) return;
    running.current = true;
    setExporting(true);
    setError('');
    setNotice('Choose the destination in Windows and review the export.');
    try {
      const receipt = await exportDocument(wordExport(preview.layout));
      if (receipt?.saved !== true || Object.keys(receipt).length !== 1) {
        throw new Error('word_receipt_invalid');
      }
      setNotice('Word document saved.');
    } catch (failure) {
      const code = typeof failure === 'string' ? failure : failure instanceof Error ? failure.message : '';
      setNotice(code === 'cancelled' ? 'Export cancelled.' : '');
      if (code !== 'cancelled') {
        setError(Object.hasOwn(errors, code) ? errors[code] : 'Could not confirm the export. Check the chosen folder before trying again.');
      }
    } finally {
      running.current = false;
      setExporting(false);
    }
  }

  return <section className="word-studio" aria-labelledby="word-studio-heading">
    <header className="word-studio-header">
      <div>
        <h2 id="word-studio-heading">{WORD_STUDIO_NAME}</h2>
        <p>{WORD_STUDIO_DESCRIPTION}</p>
      </div>
      <button type="button" className="secondary-action" disabled={exporting} onClick={onClose}>Close Word Studio</button>
    </header>
    <div className="word-studio-grid">
      <form className="word-editor" onSubmit={event => { event.preventDefault(); prepare(); }}>
        <fieldset disabled={disabled}>
          {textFields.map(([field, label]) => <div className="word-field" key={field}>
            <label htmlFor={`word-editor-${field}`}>{label}</label>
            <input id={`word-editor-${field}`} ref={field === 'title' ? firstField : undefined} value={draft[field]}
              onChange={event => update(field, event.target.value)} maxLength={DOCUMENT_LIMITS[field]}
              autoComplete="off" required={field === 'title'}/>
          </div>)}
          <div className="word-options">
            <div className="word-field">
              <label htmlFor="word-editor-paper">Paper size</label>
              <select id="word-editor-paper" value={draft.paper} onChange={event => update('paper', event.target.value === 'letter' ? 'letter' : 'a4')}>
                <option value="a4">A4</option><option value="letter">Letter</option>
              </select>
            </div>
            <div className="word-field">
              <label htmlFor="word-editor-layout">Layout</label>
              <select id="word-editor-layout" value={draft.theme} onChange={event => update('theme', event.target.value === 'brief' ? 'brief' : 'report')}>
                <option value="report">Report</option><option value="brief">Brief</option>
              </select>
            </div>
          </div>
          <div className="word-field">
            <label htmlFor="word-editor-content">Document content</label>
            <textarea id="word-editor-content" value={draft.body} onChange={event => update('body', event.target.value)}
              aria-describedby="word-editor-format" maxLength={DOCUMENT_LIMITS.body} required
              autoComplete="off" spellCheck={false} rows={10} placeholder="## Summary"/>
          </div>
          <p id="word-editor-format">Use headings, lists and tables. {draft.body.length.toLocaleString('en-GB')} of 32,000 characters.</p>
          <button className="primary-action" type="submit">Update preview</button>
        </fieldset>
        <details className="word-guide">
          <summary>Composition guide</summary>
          {guide.ok && <DocumentBlocks blocks={guide.document.blocks}/>}
        </details>
      </form>
      <div className="word-preview">
        <div className="word-preview-bar">
          <h3>Layout preview</h3>
          <button type="button" className="secondary-action" onClick={() => void save()}
            disabled={disabled || !current || !exportDocument}>Export .docx</button>
        </div>
        {preview && !current && <p role="status">Update the preview to export your changes.</p>}
        {preview && current && <p>Word sets the final page breaks when you open the file.</p>}
        {!exportDocument && <p>Word export requires the Aster Windows host.</p>}
        {notice && <p role="status">{notice}</p>}
        {error && <p className="inline-state" role="alert">{error}</p>}
        {preview
          ? <article className={`word-paper ${preview.layout.paper} ${preview.layout.theme}`} aria-label="Word document preview">
              <header className="word-paper-header">
                <h1 dir="auto">{preview.layout.title}</h1>
                {preview.layout.subtitle && <p dir="auto" className="word-subtitle">{preview.layout.subtitle}</p>}
                {preview.layout.author && <p dir="auto" className="word-author">{preview.layout.author}</p>}
              </header>
              <DocumentBlocks blocks={preview.layout.blocks}/>
            </article>
          : <p className="word-preview-empty">Your document preview will appear here.</p>}
      </div>
    </div>
  </section>;
}
