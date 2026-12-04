import { useLayoutEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { buildSkillReview, type SkillReview, type SkillWorkflow } from './skill-creator';
import type { CustomizationDraft } from './types';

const emptyWorkflow: SkillWorkflow = {
  name: '', slug: '', description: '', instructions: '', output: '', exampleInput: '', exampleOutput: '',
};

interface Props {
  disabled: boolean;
  saving: boolean;
  hasIdentifier(slug: string): boolean;
  onSave(draft: CustomizationDraft): void;
  onCancel(): void;
}

export function SkillCreator({ disabled, saving, hasIdentifier, onSave, onCancel }: Props) {
  const [workflow, setWorkflow] = useState(emptyWorkflow);
  const [review, setReview] = useState<SkillReview | null>(null);
  const [error, setError] = useState('');
  const nameField = useRef<HTMLInputElement>(null);
  const reviewHeading = useRef<HTMLHeadingElement>(null);

  useLayoutEffect(() => {
    if (review) reviewHeading.current?.focus();
    else nameField.current?.focus();
  }, [review]);

  function update(field: keyof SkillWorkflow, value: string) {
    setWorkflow(current => ({ ...current, [field]: value }));
    setError('');
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (disabled) return;
    const checked = review ? { review } : buildSkillReview(workflow);
    if ('error' in checked) {
      setError(checked.error);
      return;
    }
    if (hasIdentifier(checked.review.draft.slug)) {
      setError('A skill with this identifier already exists. Choose a different identifier.');
      return;
    }
    if (review) onSave(review.draft);
    else setReview(checked.review);
  }

  return <form className="package-editor package-creator" aria-labelledby="skill-creator-heading" onSubmit={submit}>
    <h2 id="skill-creator-heading">Skill Creator</h2>
    {review ? <>
      <h3 ref={reviewHeading} tabIndex={-1}>Review skill draft</h3>
      <dl className="package-creator-metadata">
        <dt>Name in Aster</dt><dd>{review.draft.name}</dd>
        <dt>Catalogue</dt><dd>Skills</dd>
      </dl>
      <label>{review.path}<textarea readOnly rows={14} spellCheck={false} className="package-creator-source" value={review.source}/></label>
      <p>Copy the file into its indicated folder to reuse it in an Agent Skills host.</p>
    </> : <>
      <p>Write instructions for one reusable task. Saving adds a disabled entry to Skills.</p>
      <div className="package-creator-identity">
        <label>Name<input ref={nameField} required maxLength={160} disabled={disabled} value={workflow.name} onChange={event => update('name', event.target.value)}/></label>
        <label>Skill identifier<input required minLength={3} maxLength={64} pattern="[a-z][a-z0-9]*(?:-[a-z0-9]+)*" aria-describedby="skill-creator-identifier-help" placeholder="meeting-actions" disabled={disabled} value={workflow.slug} onChange={event => update('slug', event.target.value)}/></label>
      </div>
      <p id="skill-creator-identifier-help">Use 3–64 lowercase letters, digits and single hyphens. Start with a letter and use a valid Windows folder name.</p>
      <label>Description and trigger<input required maxLength={640} aria-describedby="skill-creator-description-help" disabled={disabled} value={workflow.description} onChange={event => update('description', event.target.value)}/></label>
      <p id="skill-creator-description-help">Describe what the skill does and when to use it.</p>
      <label>Instructions<textarea required rows={5} maxLength={24000} disabled={disabled} value={workflow.instructions} onChange={event => update('instructions', event.target.value)}/></label>
      <label>Expected output<textarea required rows={2} maxLength={24000} disabled={disabled} value={workflow.output} onChange={event => update('output', event.target.value)}/></label>
      <details>
        <summary>Add an example (optional)</summary>
        <label>Example input<textarea rows={2} maxLength={24000} disabled={disabled} value={workflow.exampleInput} onChange={event => update('exampleInput', event.target.value)}/></label>
        <label>Example expected output<textarea rows={2} maxLength={24000} disabled={disabled} value={workflow.exampleOutput} onChange={event => update('exampleOutput', event.target.value)}/></label>
      </details>
      <p>Limits are 80 characters for the name, 320 for the description and 12,000 for the assembled instructions.</p>
    </>}
    {error && <p className="inline-state" role="alert">{error}</p>}
    {saving && <p role="status">Saving to the Skills catalogue…</p>}
    <div className="settings-actions">
      <button type="button" className="secondary-action" disabled={saving} onClick={onCancel}>Cancel creator</button>
      {review && <button type="button" className="secondary-action" disabled={disabled} onClick={() => { setError(''); setReview(null); }}>Edit skill draft</button>}
      <button type="submit" className="primary-action" disabled={disabled}>{review ? 'Save skill revision' : 'Review skill'}</button>
    </div>
  </form>;
}
