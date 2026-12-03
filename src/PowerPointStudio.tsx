import { useLayoutEffect, useRef, useState } from 'react';
import { blankSlide, compileDeck, LAYOUTS, SLIDE_LIMITS, validPicture } from './powerpoint-deck';
import type { DeckDraft, DeckExport, DraftSlide, Slide, Theme } from './powerpoint-deck';
import type { Bridge } from './types';
import './powerpoint-studio.css';

export const POWERPOINT_STUDIO_NAME = 'PowerPoint Studio';
export const POWERPOINT_STUDIO_DESCRIPTION = 'Compose and lay out editable slide decks.';

const errors: Record<string, string> = {
  powerpoint_file_exists: 'That filename is already in use. Export again and choose a new name.',
  powerpoint_destination_denied: 'Choose a new .pptx file in a local Windows folder.',
  powerpoint_deck_invalid: 'Review the presentation and update the preview before exporting.',
  powerpoint_export_unavailable: 'PowerPoint export requires the Aster Windows host.',
  powerpoint_picture_preview_disabled: 'Picture processing is disabled in the default build.',
  powerpoint_picture_invalid: 'Choose a supported PNG or JPEG picture within the size limit.',
  native_review_expired: 'The export review expired. Export again to review the current slides.',
  native_review_unavailable: 'The Windows review could not be opened.',
  native_dialog_busy: 'Finish the open Windows dialogue first.',
};

function content(slide: Slide) {
  switch (slide.layout) {
    case 'cover':
      return slide.subtitle && <p className="ppt-subtitle">{slide.subtitle}</p>;
    case 'bullets':
      return <ul className={slide.bullets.some(point => point.length > 60) ? 'ppt-long-points' : undefined}>
        {slide.bullets.map((point, index) => <li key={index}>{point}</li>)}
      </ul>;
    case 'table': {
      const compact = slide.headers.length >= 3 &&
        [slide.headers, ...slide.rows].some(row => row.some(cell => cell.length > 20));
      return <table className={compact ? 'ppt-long-cells' : undefined}>
        <thead><tr>{slide.headers.map((header, index) => <th key={index} scope="col">{header}</th>)}</tr></thead>
        <tbody>{slide.rows.map((row, index) => <tr key={index}>{row.map((text, col) => <td key={col}>{text}</td>)}</tr>)}</tbody>
      </table>;
    }
    case 'chart': {
      const maximum = Math.max(1, ...slide.points.map(point => point.value));
      return <div className="ppt-chart" role="group" aria-label={slide.series}>
        {slide.points.map((point, index) => <div className="ppt-bar" key={index}>
          <span>{point.label}</span><progress max={maximum} value={point.value} aria-label={point.label}/><span>{point.value}</span>
        </div>)}
      </div>;
    }
    case 'picture':
      return <figure>
        <img src={'data:image/png;base64,' + slide.picture.png} alt={slide.alt}/>
        {slide.caption && <figcaption>{slide.caption}</figcaption>}
      </figure>;
  }
}

function SlidePreview({ slide, theme }: { slide: Slide; theme: Theme }) {
  return <article className={`ppt-frame ${theme} ${slide.layout}`} aria-label="Slide preview">
    <h4 className={slide.title.length > 50 ? 'ppt-long-title' : undefined} dir="auto">{slide.title}</h4>
    {content(slide)}
  </article>;
}

export function PowerPointStudio({ bridge, locked, onClose }: {
  bridge: Pick<Bridge, 'exportPowerPoint' | 'choosePowerPointPicture'>; locked: boolean; onClose: () => void;
}) {
  const titleInput = useRef<HTMLInputElement>(null);
  const next = useRef(2);
  const running = useRef(false);
  const [draft, setDraft] = useState<DeckDraft>(() => ({ title: '', theme: 'executive', slides: [blankSlide(1, 'cover')] }));
  const [active, setActive] = useState(1);
  const [preview, setPreview] = useState<{ draft: DeckDraft; deck: DeckExport } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const disabled = locked || busy;
  const slideIndex = Math.max(0, draft.slides.findIndex(slide => slide.id === active));
  const slide = draft.slides[slideIndex];
  const exportDeck = bridge.exportPowerPoint;
  const choosePicture = bridge.choosePowerPointPicture;
  const current = preview?.draft === draft;
  const shown = preview?.deck.slides[preview.draft.slides.findIndex(item => item.id === slide.id)];

  useLayoutEffect(() => { titleInput.current?.focus(); }, []);

  function update(patch: Partial<DeckDraft>) {
    setError('');
    setNotice('');
    setDraft(previous => ({ ...previous, ...patch }));
  }

  function updateSlide(patch: Partial<Omit<DraftSlide, 'id'>>) {
    update({ slides: draft.slides.map(item => item.id === slide.id ? { ...item, ...patch } : item) });
  }

  function updateBody(body: string) {
    if (body.length <= SLIDE_LIMITS.body) {
      updateSlide({ body });
      return;
    }
    setPreview(null);
    setNotice('');
    setError('This slide exceeds 1,300 characters. Shorten its content before pasting again.');
  }

  function addSlide() {
    if (disabled || draft.slides.length >= SLIDE_LIMITS.slides) return;
    const entry = blankSlide(next.current++);
    update({ slides: [...draft.slides, entry] });
    setActive(entry.id);
  }

  function removeSlide() {
    if (disabled || draft.slides.length < 2) return;
    const slides = draft.slides.filter(item => item.id !== slide.id);
    update({ slides });
    setActive(slides[Math.min(slideIndex, slides.length - 1)].id);
  }

  function moveSlide(offset: -1 | 1) {
    const index = slideIndex + offset;
    if (disabled || index < 0 || index >= draft.slides.length) return;
    const slides = [...draft.slides];
    [slides[slideIndex], slides[index]] = [slides[index], slides[slideIndex]];
    update({ slides });
  }

  function prepare() {
    if (locked || running.current) return;
    setNotice('');
    const result = compileDeck(draft);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    setError('');
    setPreview({ draft, deck: result.value });
  }

  function reportFailure(failure: unknown, cancelled: string, fallback: string) {
    const code = typeof failure === 'string' ? failure : failure instanceof Error ? failure.message : '';
    setNotice(code === 'cancelled' ? cancelled : '');
    if (code !== 'cancelled') setError(Object.hasOwn(errors, code) ? errors[code] : fallback);
  }

  async function pick() {
    if (locked || running.current || !choosePicture) return;
    running.current = true;
    setBusy(true);
    setError('');
    setNotice('Choose a picture in Windows.');
    try {
      const picture = await choosePicture();
      if (!validPicture(picture)) throw new Error('powerpoint_picture_invalid');
      updateSlide({ picture });
      setNotice('Picture selected.');
    } catch (failure) {
      reportFailure(failure, 'Picture selection cancelled.', 'The picture could not be loaded.');
    } finally {
      running.current = false;
      setBusy(false);
    }
  }

  async function save() {
    if (locked || running.current || !current || !preview || !exportDeck) return;
    running.current = true;
    setBusy(true);
    setError('');
    setNotice('Choose the destination in Windows and review the export.');
    try {
      const receipt = await exportDeck(preview.deck);
      if (receipt?.saved !== true || Object.keys(receipt).length !== 1) throw new Error('powerpoint_receipt_invalid');
      setNotice('PowerPoint presentation saved.');
    } catch (failure) {
      reportFailure(failure, 'Export cancelled.', 'Could not confirm the export. Check the chosen folder before trying again.');
    } finally {
      running.current = false;
      setBusy(false);
    }
  }

  const bodyLabel = {
    cover: 'Subtitle (optional)', bullets: 'Bullet points', table: 'Tab-separated table',
    chart: 'Chart data', picture: 'Caption (optional)',
  }[slide.layout];

  return <section className="powerpoint-studio" aria-labelledby="powerpoint-studio-heading">
    <header className="ppt-studio-header">
      <div><h2 id="powerpoint-studio-heading">{POWERPOINT_STUDIO_NAME}</h2><p>{POWERPOINT_STUDIO_DESCRIPTION}</p></div>
      <button type="button" className="secondary-action" disabled={busy} onClick={onClose}>Close PowerPoint Studio</button>
    </header>
    <form className="ppt-editor" onSubmit={event => { event.preventDefault(); prepare(); }}>
      <fieldset disabled={disabled}>
        <div className="ppt-form-row">
          <div className="ppt-field"><label htmlFor="ppt-title">Presentation title</label>
            <input id="ppt-title" ref={titleInput} value={draft.title} maxLength={SLIDE_LIMITS.title}
              onChange={event => update({ title: event.target.value })}/></div>
          <div className="ppt-field"><label htmlFor="ppt-theme">Theme</label>
            <select id="ppt-theme" value={draft.theme} onChange={event => update({ theme: event.target.value === 'editorial' ? 'editorial' : 'executive' })}>
              <option value="executive">Executive</option><option value="editorial">Editorial</option>
            </select></div>
        </div>
        <div className="ppt-slide-list" role="group" aria-label="Slides">
          {draft.slides.map((item, index) => <button key={item.id} type="button" className="secondary-action"
            aria-label={`Slide ${index + 1}`} aria-pressed={item.id === slide.id} onClick={() => setActive(item.id)}>
            {index + 1} · {item.title.trim() || LAYOUTS.find(([value]) => value === item.layout)?.[1]}
          </button>)}
          <button type="button" className="secondary-action" disabled={draft.slides.length >= SLIDE_LIMITS.slides} onClick={addSlide}>Add slide</button>
        </div>
        <div className="ppt-actions">
          <button type="button" className="secondary-action" disabled={slideIndex === 0} onClick={() => moveSlide(-1)}>Move slide earlier</button>
          <button type="button" className="secondary-action" disabled={slideIndex === draft.slides.length - 1} onClick={() => moveSlide(1)}>Move slide later</button>
          <button type="button" className="secondary-action" disabled={draft.slides.length < 2} onClick={removeSlide}>Remove slide</button>
        </div>
        <div className="ppt-form-row">
          <div className="ppt-field"><label htmlFor="ppt-heading">Slide title</label>
            <input id="ppt-heading" value={slide.title} maxLength={slide.layout === 'cover' ? SLIDE_LIMITS.title : SLIDE_LIMITS.heading}
              placeholder={slide.layout === 'cover' ? 'Uses the presentation title if empty' : undefined}
              onChange={event => updateSlide({ title: event.target.value })}/></div>
          <div className="ppt-field"><label htmlFor="ppt-layout">Slide layout</label>
            <select id="ppt-layout" value={slide.layout} onChange={event => {
              const layout = LAYOUTS.find(([value]) => value === event.target.value)?.[0];
              if (layout) updateSlide({ layout });
            }}>{LAYOUTS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></div>
        </div>
        {slide.layout === 'chart' && <div className="ppt-field"><label htmlFor="ppt-series">Series name</label>
          <input id="ppt-series" value={slide.series} onChange={event => updateSlide({ series: event.target.value })} maxLength={28}/></div>}
        {slide.layout === 'picture' && <div className="ppt-picture-fields">
          <p>Picture processing is unavailable in the default build.</p>
          <button type="button" className="secondary-action" disabled={!choosePicture} onClick={() => void pick()}>
            {slide.picture ? 'Replace picture' : 'Choose picture'}
          </button>
          <div className="ppt-field"><label htmlFor="ppt-alt">Picture description</label><input id="ppt-alt" value={slide.alt}
            maxLength={SLIDE_LIMITS.alt} onChange={event => updateSlide({ alt: event.target.value })}/></div>
        </div>}
        <div className="ppt-field"><label htmlFor="ppt-body">{bodyLabel}</label>
          {slide.layout === 'cover' || slide.layout === 'picture'
            ? <input id="ppt-body" value={slide.body} onChange={event => updateSlide({ body: event.target.value })}
              maxLength={slide.layout === 'cover' ? SLIDE_LIMITS.subtitle : SLIDE_LIMITS.caption}/>
            : <textarea id="ppt-body" value={slide.body} rows={5} onChange={event => updateBody(event.target.value)}
              aria-describedby="ppt-body-guide"/>}
          <p id="ppt-body-guide">{{
            cover: '', bullets: 'Use one line per point, up to five points.',
            table: 'Use the first row for headings. Separate columns with tabs.',
            chart: 'Enter one label and value per line, separated by a tab.',
            picture: '',
          }[slide.layout]}</p>
        </div>
        <div className="ppt-actions">
          <button className="primary-action" type="submit">Update preview</button>
          <button className="secondary-action" type="button" disabled={!current || !exportDeck} onClick={() => void save()}>Export .pptx</button>
        </div>
      </fieldset>
    </form>
    <section className="ppt-preview" aria-labelledby="ppt-preview-label">
      <h3 id="ppt-preview-label">Presentation preview</h3>
      {!exportDeck && <p>PowerPoint export requires the Aster Windows host.</p>}
      {preview && !current && <p role="status">Update the preview to export your changes.</p>}
      {notice && <p role="status">{notice}</p>}
      {error && <p className="inline-state" role="alert">{error}</p>}
      {preview && shown ? <SlidePreview slide={shown} theme={preview.deck.theme}/>
        : <p>Update the preview to review the selected slide.</p>}
    </section>
  </section>;
}
