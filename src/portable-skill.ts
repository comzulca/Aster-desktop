export function isWindowsDeviceName(slug: string): boolean {
  return /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])$/.test(slug);
}

export function formatSkillMarkdown(slug: string, description: string, instructions: string): string {
  // JSON string quoting is valid in YAML double-quoted scalars. Escape
  // Unicode line separators explicitly for parsers that fold them as breaks.
  const quotedDescription = JSON.stringify(description)
    .replaceAll('\u2028', '\\u2028')
    .replaceAll('\u2029', '\\u2029');
  return ['---', 'name: ' + JSON.stringify(slug), 'description: ' + quotedDescription, '---', '', instructions].join('\n');
}
