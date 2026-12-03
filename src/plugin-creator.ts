import { validCustomizationDraft } from './customization-ui';
import { formatSkillMarkdown, isWindowsDeviceName } from './portable-skill';
import type { CustomizationDraft } from './types';

export interface PluginWorkflow {
  name: string;
  slug: string;
  description: string;
  inputs: string;
  steps: string;
  result: string;
  rules: string;
}

export function buildPluginReview(workflow: PluginWorkflow) {
  const { slug } = workflow;
  const description = workflow.description.trim();
  const steps = workflow.steps.trim();
  const result = workflow.result.trim();
  if (!description || !steps || !result || isWindowsDeviceName(slug)) return null;

  const sections = [
    ['Inputs', workflow.inputs.trim()],
    ['Steps', steps],
    ['Expected result', result],
    ['Rules', workflow.rules.trim()],
  ];
  const instructions = sections
    .filter(([, text]) => text)
    .map(([title, text]) => '## ' + title + '\n\n' + text)
    .join('\n\n') + '\n';
  const draft: CustomizationDraft = { kind: 'plugin', name: workflow.name.trim(), slug, description, instructions };
  if (!validCustomizationDraft(draft)) return null;

  const manifest = {
    $schema: 'https://agent-plugins.org/schemas/1.0.0/plugin.schema.json',
    name: slug,
    version: '0.1.0',
    description,
  };
  return {
    draft,
    manifest: JSON.stringify(manifest, null, 2) + '\n',
    skillPath: 'skills/' + slug + '/SKILL.md',
    skill: formatSkillMarkdown(slug, description, instructions),
  };
}
