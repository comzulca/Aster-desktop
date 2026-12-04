import { validCustomizationDraft } from './customization-ui';
import { formatSkillMarkdown, isWindowsDeviceName } from './portable-skill';
import type { CustomizationDraft } from './types';

export interface SkillWorkflow {
  name: string;
  slug: string;
  description: string;
  instructions: string;
  output: string;
  exampleInput: string;
  exampleOutput: string;
}

export interface SkillReview {
  draft: CustomizationDraft;
  path: string;
  source: string;
}

const markdownText = (text: string) => text.replace(/\r\n?/g, '\n');

export function buildSkillReview(workflow: SkillWorkflow): { review: SkillReview } | { error: string } {
  const { slug } = workflow;
  const description = workflow.description.trim();
  const steps = markdownText(workflow.instructions);
  const output = markdownText(workflow.output);
  const exampleInput = markdownText(workflow.exampleInput);
  const exampleOutput = markdownText(workflow.exampleOutput);
  const hasExample = Boolean(exampleInput.trim());

  if (hasExample !== Boolean(exampleOutput.trim())) {
    return { error: 'Complete both example fields or clear them.' };
  }

  const sections = ['## Instructions\n\n' + steps, '## Expected output\n\n' + output];
  if (hasExample) sections.push('## Example\n\n### Input\n\n' + exampleInput + '\n\n### Expected output\n\n' + exampleOutput);
  const instructions = sections.join('\n\n') + '\n';
  const draft: CustomizationDraft = { kind: 'skill', name: workflow.name.trim(), slug, description, instructions };
  if (!description || !steps.trim() || !output.trim() || isWindowsDeviceName(slug) || !validCustomizationDraft(draft)) {
    return { error: 'Check the skill identifier, required fields and text limits.' };
  }

  return { review: { draft, path: slug + '/SKILL.md', source: formatSkillMarkdown(slug, description, instructions) } };
}
