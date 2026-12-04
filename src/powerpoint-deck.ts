export const SLIDE_LIMITS = {
  slides: 20, title: 80, heading: 64, subtitle: 96, bullets: 5, bullet: 88,
  columns: 4, tableRows: 6, cell: 32, chartRows: 6, chartLabel: 26,
  alt: 100, caption: 84, imageCount: 4, imageBytes: 768 * 1024,
  totalImageBytes: 2 * 1024 * 1024, imageEdge: 2048, imagePixels: 2_500_000, body: 1_300,
} as const;

export const LAYOUTS = [
  ['cover', 'Cover'], ['bullets', 'Bullets'], ['table', 'Table'], ['chart', 'Bar chart'], ['picture', 'Picture'],
] as const;

type Layout = typeof LAYOUTS[number][0];
export type Theme = 'executive' | 'editorial';
export type Picture = { png: string; width: number; height: number };
type ChartPoint = { label: string; value: number };
type SlideContent =
  | { layout: 'cover'; subtitle: string }
  | { layout: 'bullets'; bullets: string[] }
  | { layout: 'table'; headers: string[]; rows: string[][] }
  | { layout: 'chart'; series: string; points: ChartPoint[] }
  | { layout: 'picture'; picture: Picture; alt: string; caption: string };
export type Slide = { title: string } & SlideContent;
export type DeckExport = { version: 1; title: string; theme: Theme; slides: Slide[] };
export type DraftSlide = {
  id: number; title: string; layout: Layout; body: string; series: string; picture: Picture | null; alt: string;
};
export type DeckDraft = { title: string; theme: Theme; slides: DraftSlide[] };

type Result<T> = { ok: true; value: T } | { ok: false; error: string };
const error = (message: string): Result<never> => ({ ok: false, error: message });
const invalid = /[\u0000-\u001f\u007f-\u009f\uD800-\uDFFF\uFFFE\uFFFF]/u;

export const blankSlide = (id: number, layout: Layout = 'bullets'): DraftSlide => ({
  id, layout, title: '', body: '', series: 'Value', picture: null, alt: '',
});

function plain(text: string, cap: number, optional = false): boolean {
  return (optional || text.length > 0) && text.length <= cap && !invalid.test(text);
}

export function pictureBytes(picture: Picture): number {
  const padding = picture.png.endsWith('==') ? 2 : picture.png.endsWith('=') ? 1 : 0;
  return (picture.png.length / 4) * 3 - padding;
}

export function validPicture(picture: unknown): picture is Picture {
  if (!picture || typeof picture !== 'object') return false;
  const { png, width, height } = picture as Picture;
  return Object.keys(picture).sort().join('|') === 'height|png|width' &&
    typeof png === 'string' && png.startsWith('iVBORw0KGgo') &&
    png.length % 4 === 0 && png.length <= 4 * Math.ceil(SLIDE_LIMITS.imageBytes / 3) &&
    /^[a-z0-9+/]+={0,2}$/i.test(png) &&
    Number.isInteger(width) && width > 0 && width <= SLIDE_LIMITS.imageEdge &&
    Number.isInteger(height) && height > 0 && height <= SLIDE_LIMITS.imageEdge &&
    width * height <= SLIDE_LIMITS.imagePixels && pictureBytes(picture as Picture) <= SLIDE_LIMITS.imageBytes;
}

function tabular(body: string): string[][] {
  return body.replace(/\r\n?/g, '\n').split('\n').filter(line => line.trim())
    .map(line => line.split('\t').map(value => value.trim()));
}

function compileSlide(item: DraftSlide, deckTitle: string): Result<Slide> {
  if (item.body.length > SLIDE_LIMITS.body) return error('Keep slide content within 1,300 characters.');
  const title = item.title.trim() || (item.layout === 'cover' ? deckTitle : '');
  if (!plain(title, item.layout === 'cover' ? SLIDE_LIMITS.title : SLIDE_LIMITS.heading)) {
    return error('Enter a slide title within its character limit.');
  }
  if (item.layout === 'cover') {
    const subtitle = item.body.trim();
    return plain(subtitle, SLIDE_LIMITS.subtitle, true)
      ? { ok: true, value: { title, layout: 'cover', subtitle } } : error('Keep the subtitle on one line.');
  }
  if (item.layout === 'bullets') {
    const bullets = item.body.replace(/\r\n?/g, '\n').split('\n').map(line => line.trim()).filter(Boolean);
    if (!bullets.length || bullets.length > SLIDE_LIMITS.bullets || bullets.some(line => !plain(line, SLIDE_LIMITS.bullet))) {
      return error('Enter one to five points with up to 88 characters each.');
    }
    return { ok: true, value: { title, layout: 'bullets', bullets } };
  }
  if (item.layout === 'table') {
    const [headers = [], ...rows] = tabular(item.body);
    if (!headers.length || headers.length > SLIDE_LIMITS.columns ||
        headers.some(cell => !plain(cell, SLIDE_LIMITS.cell)) ||
        !rows.length || rows.length > SLIDE_LIMITS.tableRows ||
        rows.some(row => row.length !== headers.length || row.some(cell => !plain(cell, SLIDE_LIMITS.cell, true)))) {
      return error('Use one to four named columns and one to six equally sized data rows. Limit each cell to 32 characters.');
    }
    return { ok: true, value: { title, layout: 'table', headers, rows } };
  }
  if (item.layout === 'chart') {
    const series = item.series.trim();
    const rows = tabular(item.body);
    const invalidRow = rows.some(row => row.length !== 2 || !plain(row[0], SLIDE_LIMITS.chartLabel) ||
      !/^(?:0|[1-9][0-9]{0,6})(?:\.[0-9]{1,2})?$/.test(row[1]));
    if (!plain(series, 28) || !rows.length || rows.length > SLIDE_LIMITS.chartRows || invalidRow) {
      return error('Enter a series name and one to six labels with a nonnegative decimal value, separated by tabs.');
    }
    const points = rows.map(([label, value]) => ({ label, value: Number(value) }));
    return { ok: true, value: { title, layout: 'chart', series, points } };
  }
  const caption = item.body.trim();
  const alt = item.alt.trim();
  if (!validPicture(item.picture) || !plain(alt, SLIDE_LIMITS.alt) || !plain(caption, SLIDE_LIMITS.caption, true)) {
    return error('Choose a picture, add its description and keep the caption within 84 characters.');
  }
  return { ok: true, value: { title, layout: 'picture', picture: item.picture, alt, caption } };
}

export function compileDeck(draft: DeckDraft): Result<DeckExport> {
  const title = draft.title.trim();
  if (!plain(title, SLIDE_LIMITS.title)) return error('Enter a presentation title of up to 80 characters.');
  if (!draft.slides.length || draft.slides.length > SLIDE_LIMITS.slides) return error('Use one to twenty slides.');
  const slides: Slide[] = [];
  let pictures = 0;
  let size = 0;
  for (const [index, item] of draft.slides.entries()) {
    const slide = compileSlide(item, title);
    if (!slide.ok) return error(`Slide ${index + 1}. ${slide.error}`);
    if (slide.value.layout === 'picture') {
      pictures++;
      size += pictureBytes(slide.value.picture);
      if (pictures > SLIDE_LIMITS.imageCount || size > SLIDE_LIMITS.totalImageBytes) {
        return error('Use up to four pictures and 2 MiB of picture data in the presentation.');
      }
    }
    slides.push(slide.value);
  }
  return { ok: true, value: { version: 1, title, theme: draft.theme, slides } };
}
