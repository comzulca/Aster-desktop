import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { Customization } from './Customization';
import { buildPluginReview } from './plugin-creator';
import { baseline, fakeBridge } from './test-fixtures';
import type { Bridge, CustomizationEntry, CustomizationSnapshot } from './types';

afterEach(cleanup);

const github: CustomizationEntry = {
  id: 'builtin:github', kind: 'plugin', name: 'GitHub', description: 'Built-in connector',
  enabled: false, readOnly: true, availability: 'built-in-connector', entryRevision: 4,
};
type SaveIntent = Parameters<NonNullable<Bridge['saveCustomization']>>[0];

function fixture(entries: CustomizationEntry[] = [github]) {
  const { bridge } = fakeBridge({
    ...baseline, configured: false, credentialAvailable: false,
    credentialValidation: 'missing', availability: 'needs_credential',
  });
  let catalogue: CustomizationSnapshot = { revision: 4, entries };
  const get = vi.fn(async () => structuredClone(catalogue));
  const save = vi.fn(async ({ expectedRevision, package: draft }: SaveIntent) => {
    if (expectedRevision !== catalogue.revision) throw new Error('fixture_conflict');
    const revision = catalogue.revision + 1;
    const entry: CustomizationEntry = {
      id: 'plugin:' + draft.slug, kind: draft.kind, name: draft.name, description: draft.description,
      enabled: false, readOnly: false, availability: 'instructions-only', entryRevision: revision,
    };
    catalogue = { revision, entries: [...catalogue.entries, entry] };
    return structuredClone(catalogue);
  });
  bridge.getCustomization = get;
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = save;
  bridge.importCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  bridge.generateCustomization = vi.fn();
  return { bridge, get, save, advanceRevision: () => { catalogue = { ...catalogue, revision: catalogue.revision + 1 }; } };
}

const name = 'Document summary';
const slug = 'document-summary';
const description = 'Summarise a "sample": <script>fixture</script>.';
const inputs = 'The document under review.';
const steps = '1. Read the document.\n2. Extract the key points.';
const result = 'Three bullets for the reader.';
const rules = 'Mark missing details as unspecified.';
const instructions = [
  '## Inputs\n\n' + inputs, '## Steps\n\n' + steps,
  '## Expected result\n\n' + result, '## Rules\n\n' + rules,
].join('\n\n') + '\n';

const button = (label: string) => screen.getByRole('button', { name: label }) as HTMLButtonElement;
const field = (label: string) => screen.getByRole('textbox', { name: label }) as HTMLInputElement | HTMLTextAreaElement;
async function openCreator() {
  await screen.findByText('GitHub');
  await userEvent.click(button('Plugin Creator'));
}
function fillWorkflow(identifier = slug) {
  for (const [label, value] of [
    ['Name', name], ['Package identifier', identifier], ['Purpose and use', description],
    ['Inputs (optional)', inputs], ['Workflow steps', steps], ['Expected result', result], ['Rules (optional)', rules],
  ]) fireEvent.change(field(label), { target: { value } });
}
async function review() {
  fillWorkflow();
  await userEvent.click(button('Review draft'));
}
async function renderPluginPanel(bridge: Bridge) {
  render(<Customization bridge={bridge} locked={false}/>);
  await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
  await screen.findByText('GitHub');
}

describe('Plugin Creator', () => {
  it('bounds Unicode text and the complete assembled instructions (T-114)', () => {
    const workflow = { name: '🧩'.repeat(80), slug, description: 'é'.repeat(320), inputs: '', steps: 'x', result, rules: '' };
    const { draft } = buildPluginReview(workflow)!;
    expect(draft.instructions).toBe('## Steps\n\nx\n\n## Expected result\n\n' + result + '\n');
    const maxSteps = '🧩'.repeat(12000 - draft.instructions.length + 1);
    expect(buildPluginReview({ ...workflow, steps: maxSteps })).not.toBeNull();
    expect(buildPluginReview({ ...workflow, steps: maxSteps + 'x' })).toBeNull();
    expect(buildPluginReview({ ...workflow, name: workflow.name + 'x' })).toBeNull();
    expect(buildPluginReview({ ...workflow, description: workflow.description + 'x' })).toBeNull();
    expect(buildPluginReview({ ...workflow, result: '  ' })).toBeNull();
  });

  it('serialises the same draft deterministically and quotes frontmatter scalars (T-112)', () => {
    const quoted = 'Quotes: "one" \\ two\u2028three\u2029four';
    const workflow = { name, slug, description: quoted, inputs, steps, result, rules };
    const first = buildPluginReview(workflow)!;
    expect(first).toEqual(buildPluginReview(workflow));
    expect(first.skill).toContain('description: "Quotes: \\"one\\" \\\\ two\\u2028three\\u2029four"\n');
    expect(JSON.parse(first.manifest).description).toBe(quoted);
  });

  it('reviews exact portable files and saves a disabled catalogue entry from Plugins (T-111–113)', async () => {
    const host = fixture();
    render(<App bridge={host.bridge}/>);
    await userEvent.click(button('Settings'));
    await userEvent.click(button('Addons'));
    await userEvent.click(button('Open Addons workspace'));
    expect(screen.queryByRole('button', { name: 'Plugin Creator' })).toBeNull();
    await userEvent.click(screen.getByRole('tab', { name: 'Plugins' }));
    expect(button('Add plugin')).toBeTruthy();
    await openCreator();
    expect(document.activeElement).toBe(field('Name'));
    expect(button('Return to chat').disabled).toBe(true);
    expect(button('Generate with GPT-6 Luna').disabled).toBe(true);
    await review();
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Review plugin draft' }));
    expect(field('Instructions').value).toBe(instructions);
    await userEvent.click(screen.getByText('Portable package files'));
    expect(JSON.parse(field('plugin.json').value)).toEqual({
      $schema: 'https://agent-plugins.org/schemas/1.0.0/plugin.schema.json',
      name: slug, version: '0.1.0', description,
    });
    expect(field('skills/document-summary/SKILL.md').value).toBe(
      '---\nname: "document-summary"\ndescription: ' + JSON.stringify(description) + '\n---\n\n' + instructions,
    );
    expect(document.querySelector('.customization-page script')).toBeNull();
    expect(host.save).not.toHaveBeenCalled();
    await userEvent.click(button('Edit workflow'));
    expect(field('Expected result').value).toBe(result);
    expect(field('Inputs (optional)').value).toBe(inputs);
    await userEvent.click(button('Review draft'));
    await userEvent.click(button('Save package revision'));
    await screen.findByText('Plugin saved to the local catalogue. It starts disabled.');
    expect(host.save).toHaveBeenCalledExactlyOnceWith({
      expectedRevision: 4, package: { kind: 'plugin', slug, name, description, instructions },
    });
    expect((screen.getByRole('switch', { name: 'Enable Document summary' }) as HTMLInputElement).checked).toBe(false);
    expect(screen.getByText('GitHub')).toBeTruthy();
    expect(document.activeElement).toBe(button('Plugin Creator'));
    expect(button('Return to chat').disabled).toBe(false);
    for (const call of [host.bridge.sendMessage, host.bridge.generateCustomization, host.bridge.importCustomization, host.bridge.setCustomizationEnabled]) {
      expect(call).not.toHaveBeenCalled();
    }
  });

  it('rejects an existing identity even when search hides the entry and clears a cancelled draft (T-113/114)', async () => {
    const host = fixture([github, {
      ...github, id: 'plugin:document-summary', name, description, readOnly: false, availability: 'instructions-only',
    }]);
    await renderPluginPanel(host.bridge);
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search plugins' }), { target: { value: 'GitHub' } });
    expect(screen.queryByText(name)).toBeNull();
    await openCreator();
    await review();
    expect(screen.getByRole('alert').textContent).toMatch(/already exists/);
    expect(host.save).not.toHaveBeenCalled();
    await userEvent.click(button('Cancel creator'));
    expect(document.activeElement).toBe(button('Plugin Creator'));
    expect(screen.queryByText(name)).toBeNull();
    await openCreator();
    expect(field('Name').value).toBe('');
  });

  it.each(['../fixture', 'nul', 'lpt1', 'invalid--name'])('rejects the identifier %s at the review boundary (T-114)', async identifier => {
    const host = fixture();
    await renderPluginPanel(host.bridge);
    await openCreator();
    fillWorkflow(identifier);
    fireEvent.submit(screen.getByRole('form', { name: 'Plugin Creator' }));
    expect(screen.getByRole('alert').textContent).toMatch(/identifier/);
    expect(screen.queryByRole('button', { name: 'Save package revision' })).toBeNull();
    expect(host.save).not.toHaveBeenCalled();
  });

  it('retains the reviewed draft on a stale host revision without retrying (T-114)', async () => {
    const host = fixture();
    await renderPluginPanel(host.bridge);
    await openCreator();
    await review();
    host.advanceRevision();
    await userEvent.click(button('Save package revision'));
    expect(await screen.findByText(/catalogue change could not be verified/)).toBeTruthy();
    expect(field('Instructions').value).toBe(instructions);
    expect(button('Save package revision').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
    expect(host.get).toHaveBeenCalledOnce();
    await userEvent.click(button('Cancel creator'));
    expect(screen.queryByRole('form', { name: 'Plugin Creator' })).toBeNull();
  });

  it('rejects a success receipt that does not identify the newly saved package (T-114)', async () => {
    const host = fixture();
    host.save.mockResolvedValueOnce({ revision: 5, entries: [github] });
    await renderPluginPanel(host.bridge);
    await openCreator();
    await review();
    await userEvent.click(button('Save package revision'));
    expect(await screen.findByText(/catalogue change could not be verified/)).toBeTruthy();
    expect(button('Save package revision').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
  });

  it('requires the reviewed entry to be present in the catalogue reread (T-114)', async () => {
    const host = fixture();
    await renderPluginPanel(host.bridge);
    await openCreator();
    await review();
    host.get.mockResolvedValueOnce({ revision: 6, entries: [github] });
    await userEvent.click(button('Save package revision'));
    expect(await screen.findByText(/catalogue change could not be verified/)).toBeTruthy();
    expect(field('Instructions').value).toBe(instructions);
    expect(host.save).toHaveBeenCalledOnce();
  });

  it('admits a single save while the host is busy (T-114)', async () => {
    const host = fixture();
    const save = host.save.getMockImplementation()!;
    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    host.save.mockImplementationOnce(async intent => {
      await gate;
      return save(intent);
    });
    await renderPluginPanel(host.bridge);
    await openCreator();
    await review();
    const form = screen.getByRole('form', { name: 'Plugin Creator' });
    fireEvent.submit(form);
    fireEvent.submit(form);
    expect(button('Cancel creator').disabled).toBe(true);
    expect(button('Save package revision').disabled).toBe(true);
    expect(host.save).toHaveBeenCalledOnce();
    await act(async () => { release(); });
    await waitFor(() => expect(screen.getByRole('switch', { name: 'Enable Document summary' })).toBeTruthy());
  });
});
