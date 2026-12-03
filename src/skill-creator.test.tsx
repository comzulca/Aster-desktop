import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { Customization } from './Customization';
import { buildSkillReview } from './skill-creator';
import { baseline, fakeBridge } from './test-fixtures';
import type { Bridge, CustomizationEntry, CustomizationSnapshot } from './types';

afterEach(cleanup);

const slug = 'meeting-actions';
const name = 'Meeting actions';
const description = 'Extract actions with "owners": use for meeting notes.';
const steps = '1. Read the notes.\n2. Extract actions with owners.';
const output = 'A list with one action per line.';
const exampleInput = 'Sam will confirm the date.';
const exampleOutput = 'Sam — confirm the date.';
const instructions = [
  '## Instructions\n\n' + steps, '## Expected output\n\n' + output,
  '## Example\n\n### Input\n\n' + exampleInput + '\n\n### Expected output\n\n' + exampleOutput,
].join('\n\n') + '\n';
const skillFile = '---\nname: "' + slug + '"\ndescription: ' + JSON.stringify(description) + '\n---\n\n' + instructions;

const builder: CustomizationEntry = {
  id: 'skill:aster-builder', kind: 'skill', name: 'Aster Builder', description: 'Bundled workflow',
  enabled: false, readOnly: true, availability: 'instructions-only', entryRevision: 0,
};
const existingPlugin: CustomizationEntry = {
  id: 'plugin:' + slug, kind: 'plugin', name: 'Existing plugin', description: 'Different catalogue namespace',
  enabled: false, readOnly: false, availability: 'instructions-only', entryRevision: 1,
};
type SaveIntent = Parameters<NonNullable<Bridge['saveCustomization']>>[0];

function fixture() {
  const { bridge } = fakeBridge({
    ...baseline, configured: false, credentialAvailable: false,
    credentialValidation: 'missing', availability: 'needs_credential',
  });
  let catalogue: CustomizationSnapshot = { revision: 7, entries: [builder, existingPlugin] };
  const get = vi.fn(async () => structuredClone(catalogue));
  function commit({ expectedRevision, package: draft }: SaveIntent) {
    if (expectedRevision !== catalogue.revision) throw new Error('private_store_conflict');
    const revision = catalogue.revision + 1;
    const entry: CustomizationEntry = {
      id: draft.kind + ':' + draft.slug, kind: draft.kind, name: draft.name, description: draft.description,
      enabled: false, readOnly: false, availability: 'instructions-only', entryRevision: revision,
    };
    if (catalogue.entries.some(current => current.id === entry.id)) throw new Error('fixture_duplicate');
    catalogue = { revision, entries: [...catalogue.entries, entry] };
    return structuredClone(catalogue);
  }
  const save = vi.fn(async (intent: SaveIntent) => commit(intent));
  bridge.getCustomization = get;
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = save;
  bridge.importCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  bridge.generateCustomization = vi.fn();
  return { bridge, get, save, commit, advanceRevision: () => { catalogue = { ...catalogue, revision: catalogue.revision + 1 }; } };
}

const button = (label: string) => screen.getByRole('button', { name: label }) as HTMLButtonElement;
const field = (label: string) => screen.getByRole('textbox', { name: label }) as HTMLInputElement | HTMLTextAreaElement;
const editor = () => screen.getByRole('form', { name: 'Skill Creator' });
async function openCreator() {
  await screen.findByText('Aster Builder');
  await userEvent.click(button('Skill Creator'));
}
async function renderCreator(bridge: Bridge) {
  render(<Customization bridge={bridge} locked={false}/>);
  await openCreator();
}
function fillSkill(identifier = slug) {
  for (const [label, value] of [
    ['Name', name], ['Skill identifier', identifier], ['Description and trigger', description],
    ['Instructions', steps], ['Expected output', output],
  ]) fireEvent.change(field(label), { target: { value } });
}
async function fillExample(input: string, result: string) {
  await userEvent.click(screen.getByText('Add an example (optional)'));
  fireEvent.change(field('Example input'), { target: { value: input } });
  fireEvent.change(field('Example expected output'), { target: { value: result } });
}
async function review() {
  fillSkill();
  await userEvent.click(button('Review skill'));
}

describe('Skill Creator', () => {
  it('checks the exact Aster character bounds, including combined Markdown (T-119)', () => {
    const workflow = {
      name: '🧩'.repeat(80), slug, description: 'é'.repeat(320), instructions: 'x', output, exampleInput: '', exampleOutput: '',
    };
    const result = buildSkillReview(workflow);
    if ('error' in result) throw new Error(result.error);
    const maxSteps = '🧩'.repeat(12000 - result.review.draft.instructions.length + 1);
    expect(buildSkillReview({ ...workflow, instructions: maxSteps })).toHaveProperty('review');
    expect(buildSkillReview({ ...workflow, instructions: maxSteps + 'x' })).toHaveProperty('error');
    expect(buildSkillReview({ ...workflow, name: workflow.name + 'x' })).toHaveProperty('error');
    expect(buildSkillReview({ ...workflow, description: workflow.description + 'x' })).toHaveProperty('error');
    expect(buildSkillReview({ ...workflow, description: '   ' })).toHaveProperty('error');
    expect(buildSkillReview({ ...workflow, output: '   ' })).toHaveProperty('error');
  });

  it('normalises Windows line endings and quotes frontmatter deterministically (T-117)', () => {
    const workflow = {
      name, slug, description: 'Quote: "one" \\ two\u2028three\u2029four',
      instructions: 'Step one.\r\nStep two.', output, exampleInput: '', exampleOutput: '',
    };
    const result = buildSkillReview(workflow);
    if ('error' in result) throw new Error(result.error);
    expect(result).toEqual(buildSkillReview({ ...workflow, instructions: 'Step one.\nStep two.' }));
    expect(result.review.source).toContain('description: "Quote: \\"one\\" \\\\ two\\u2028three\\u2029four"\n');
    expect(result.review.source.endsWith(result.review.draft.instructions)).toBe(true);
    expect(result.review.draft.instructions).not.toContain('## Example');
  });

  it('preserves significant indentation and Markdown hard breaks (T-117)', () => {
    const body = '    text in a code block\n\nA first line with a hard break.  \nA second line.';
    const result = buildSkillReview({ name, slug, description, instructions: body, output, exampleInput: '', exampleOutput: '' });
    if ('error' in result) throw new Error(result.error);
    expect(result.review.source).toContain('\n\n' + body + '\n\n');
    expect(result.review.draft.instructions).toContain('\n\n' + body + '\n\n');
  });

  it('opens only from Skills, previews SKILL.md and saves a disabled skill (T-116–118)', async () => {
    const host = fixture();
    render(<App bridge={host.bridge}/>);
    await userEvent.click(button('Settings'));
    await userEvent.click(button('Addons'));
    await userEvent.click(button('Open Addons workspace'));
    await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
    expect(screen.queryByRole('button', { name: 'Skill Creator' })).toBeNull();
    await userEvent.click(screen.getByRole('tab', { name: 'Skills' }));
    expect(screen.queryByRole('button', { name: 'Plugin Creator' })).toBeNull();
    await openCreator();
    expect((screen.getByRole('tab', { name: 'Plugins' }) as HTMLButtonElement).disabled).toBe(true);
    expect(button('Return to chat').disabled).toBe(true);
    expect(document.activeElement).toBe(field('Name'));
    fillSkill();
    await fillExample(exampleInput, exampleOutput);
    await userEvent.click(button('Review skill'));
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Review skill draft' }));
    expect(field('meeting-actions/SKILL.md').readOnly).toBe(true);
    expect(field('meeting-actions/SKILL.md').value).toBe(skillFile);
    expect(host.save).not.toHaveBeenCalled();
    await userEvent.click(button('Edit skill draft'));
    expect(field('Description and trigger').value).toBe(description);
    await userEvent.click(screen.getByText('Add an example (optional)'));
    expect(field('Example expected output').value).toBe(exampleOutput);
    await userEvent.click(button('Review skill'));
    await userEvent.click(button('Save skill revision'));
    await screen.findByText('Skill saved to the Skills catalogue. It starts disabled.');
    expect(host.save).toHaveBeenCalledExactlyOnceWith({
      expectedRevision: 7, package: { kind: 'skill', slug, name, description, instructions },
    });
    expect(document.activeElement).toBe(button('Skill Creator'));
    expect(button('Return to chat').disabled).toBe(false);
    expect((screen.getByRole('switch', { name: 'Enable Meeting actions' }) as HTMLInputElement).checked).toBe(false);
    expect(screen.getByText('Aster Builder')).toBeTruthy();
    for (const call of [host.bridge.sendMessage, host.bridge.generateCustomization, host.bridge.importCustomization, host.bridge.setCustomizationEnabled]) {
      expect(call).not.toHaveBeenCalled();
    }
  });

  it('denies a bundled skill identity in the same catalogue (T-119)', async () => {
    const host = fixture();
    await renderCreator(host.bridge);
    fillSkill('aster-builder');
    await userEvent.click(button('Review skill'));
    expect(screen.getByRole('alert').textContent).toMatch(/already exists/);
    expect(host.save).not.toHaveBeenCalled();
    await userEvent.click(button('Cancel creator'));
    expect(document.activeElement).toBe(button('Skill Creator'));
    await openCreator();
    expect(field('Name').value).toBe('');
  });

  it('requires both halves of an optional example and permits correction (T-116)', async () => {
    const host = fixture();
    await renderCreator(host.bridge);
    fillSkill();
    await fillExample(exampleInput, '');
    await userEvent.click(button('Review skill'));
    expect(screen.getByRole('alert').textContent).toMatch(/both example fields/);
    expect(host.save).not.toHaveBeenCalled();
    fireEvent.change(field('Example expected output'), { target: { value: exampleOutput } });
    await userEvent.click(button('Review skill'));
    expect(field('meeting-actions/SKILL.md').value).toBe(skillFile);
  });

  it.each(['../actions', 'con', 'lpt9', 'invalid--slug'])('rejects the identifier %s on review (T-119)', async identifier => {
    const host = fixture();
    await renderCreator(host.bridge);
    fillSkill(identifier);
    fireEvent.submit(editor());
    expect(screen.getByRole('alert').textContent).toMatch(/identifier/);
    expect(screen.queryByRole('button', { name: 'Save skill revision' })).toBeNull();
    expect(host.save).not.toHaveBeenCalled();
  });

  it('retains a selectable preview after a stale save, with no retry (T-119)', async () => {
    const host = fixture();
    await renderCreator(host.bridge);
    await review();
    const reviewed = field('meeting-actions/SKILL.md').value;
    host.advanceRevision();
    await userEvent.click(button('Save skill revision'));
    expect(await screen.findByText(/catalogue change could not be verified/)).toBeTruthy();
    expect(field('meeting-actions/SKILL.md').value).toBe(reviewed);
    expect(button('Save skill revision').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
    expect(host.get).toHaveBeenCalledOnce();
  });

  it('rejects a plausible receipt that identifies a plugin instead of the skill (T-119)', async () => {
    const host = fixture();
    host.save.mockResolvedValueOnce({ revision: 8, entries: [builder, { ...existingPlugin, name, description, entryRevision: 8 }] });
    await renderCreator(host.bridge);
    await review();
    await userEvent.click(button('Save skill revision'));
    expect(await screen.findByText(/catalogue change could not be verified/)).toBeTruthy();
    expect(button('Save skill revision').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
    expect(host.get).toHaveBeenCalledOnce();
  });

  it('keeps one save in flight and guards cancel while it completes (T-119)', async () => {
    const host = fixture();
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    host.save.mockImplementationOnce(async intent => {
      await pending;
      return host.commit(intent);
    });
    await renderCreator(host.bridge);
    await review();
    const form = editor();
    fireEvent.submit(form);
    fireEvent.submit(form);
    expect(button('Cancel creator').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
    await act(async () => { release(); });
    expect(await screen.findByText('Skill saved to the Skills catalogue. It starts disabled.')).toBeTruthy();
  });
});
