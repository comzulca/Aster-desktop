import { useLayoutEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { buildPluginReview, type PluginWorkflow } from './plugin-creator';
import type { CustomizationDraft } from './types';

const emptyWorkflow: PluginWorkflow = { name: '', slug: '', description: '', inputs: '', steps: '', result: '', rules: '' };

interface Props {
  disabled: boolean;
  saving: boolean;
  hasIdentifier(slug: string): boolean;
  onSave(draft: CustomizationDraft): void;
  onCancel(): void;
}

export function PluginCreator({ disabled, saving, hasIdentifier, onSave, onCancel }: Props) {
  const [workflow, setWorkflow] = useState(emptyWorkflow);
  const [review, setReview] = useState<ReturnType<typeof buildPluginReview>>(null);
  const [error, setError] = useState('');
  const nameField = useRef<HTMLInputElement>(null);
  const reviewHeading = useRef<HTMLHeadingElement>(null);

  useLayoutEffect(() => {
    if (review) reviewHeading.current?.focus();
    else nameField.current?.focus();
  }, [review]);

  function update(field: keyof PluginWorkflow, value: string) {
    setWorkflow(current => ({ ...current, [field]: value }));
    setError('');
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (disabled) return;
    const candidate = review ?? buildPluginReview(workflow);
    if (!candidate) {
      setError('Check the package identifier, required fields and text limits.');
      return;
    }
    if (hasIdentifier(candidate.draft.slug)) {
      setError('A plugin with this package identifier already exists. Choose a different identifier.');
      return;
    }
    if (review) onSave(review.draft);
    else setReview(candidate);
  }

  return <form className="package-editor package-creator" aria-labelledby="plugin-creator-heading" onSubmit={submit}>
    <h2 id="plugin-creator-heading">Plugin Creator</h2>
    {review ? <>
      <h3 ref={reviewHeading} tabIndex={-1}>Review plugin draft</h3>
      <dl className="package-creator-metadata">
        <dt>Name</dt><dd>{review.draft.name}</dd>
        <dt>Package identifier</dt><dd>{review.draft.slug}</dd>
        <dt>Purpose and use</dt><dd>{review.draft.description}</dd>
      </dl>
      <label>Instructions<textarea readOnly rows={8} value={review.draft.instructions}/></label>
      <details>
        <summary>Portable package files</summary>
        <p>Copy these files into the indicated paths to assemble an Agent Plugins package.</p>
        <label>plugin.json<textarea readOnly rows={6} spellCheck={false} value={review.manifest}/></label>
        <label>{review.skillPath}<textarea readOnly rows={8} spellCheck={false} value={review.skill}/></label>
      </details>
    </> : <>
      <p>Describe a repeatable workflow. Saving adds a disabled instruction package to the local catalogue.</p>
      <div className="package-creator-identity">
        <label>Name<input ref={nameField} required maxLength={160} disabled={disabled} value={workflow.name} onChange={event => update('name', event.target.value)}/></label>
        <label>Package identifier<input required minLength={3} maxLength={64} pattern="[a-z][a-z0-9]*(?:-[a-z0-9]+)*" aria-describedby="plugin-creator-identifier-help" placeholder="document-summary" disabled={disabled} value={workflow.slug} onChange={event => update('slug', event.target.value)}/></label>
      </div>
      <p id="plugin-creator-identifier-help">Use 3–64 lowercase letters, digits and single hyphens. Start with a letter and use a name that is valid as a folder on Windows.</p>
      <label>Purpose and use<input required maxLength={640} disabled={disabled} value={workflow.description} onChange={event => update('description', event.target.value)}/></label>
      <label>Inputs (optional)<textarea rows={2} maxLength={24000} disabled={disabled} value={workflow.inputs} onChange={event => update('inputs', event.target.value)}/></label>
      <label>Workflow steps<textarea required rows={4} maxLength={24000} disabled={disabled} value={workflow.steps} onChange={event => update('steps', event.target.value)}/></label>
      <label>Expected result<textarea required rows={2} maxLength={24000} disabled={disabled} value={workflow.result} onChange={event => update('result', event.target.value)}/></label>
      <label>Rules (optional)<textarea rows={2} maxLength={24000} disabled={disabled} value={workflow.rules} onChange={event => update('rules', event.target.value)}/></label>
      <p>Limits are 80 characters for the name, 320 for the purpose and 12,000 for the assembled instructions.</p>
    </>}
    {error && <p className="inline-state" role="alert">{error}</p>}
    {saving && <p role="status">Saving to the local catalogue…</p>}
    <div className="settings-actions">
      <button type="button" className="secondary-action" disabled={saving} onClick={onCancel}>Cancel creator</button>
      {review && <button type="button" className="secondary-action" disabled={disabled} onClick={() => { setError(''); setReview(null); }}>Edit workflow</button>}
      <button type="submit" className="primary-action" disabled={disabled}>{review ? 'Save package revision' : 'Review draft'}</button>
    </div>
  </form>;
}
