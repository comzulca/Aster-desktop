import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Bridge, CustomizationDraft, CustomizationEntry, CustomizationSnapshot, GenerationBinding, GenerationFinished, PackageKind } from './types';
import { validCustomization, validCustomizationDraft, validCustomizationPackage } from './customization-ui';
import { scalarCount } from './personalization-ui';
import { utf8Bytes } from './policy';
import { ExcelStudio } from './ExcelStudio';
import { Gmail } from './GmailPanel';
import { GoogleDrive } from './GoogleDrive';
import { GoogleCalendar } from './GoogleCalendar';
import { OutlookEmail } from './OutlookEmail';
import { PowerPointStudio } from './PowerPointStudio';
import { WordStudio } from './WordStudio';
import './addons-connectors.css';
import { BlenderPreview } from './BlenderPreview';
import { SlackPlugin } from './SlackPlugin';
import { VaultSettings } from './VaultSettings';
import { GitHubAccount } from './GitHubAccount';
import { GenerateCustomization } from './GenerateCustomization';
import { PluginCreator } from './PluginCreator';
import { SkillCreator } from './SkillCreator';
import { AsterSecurityAudit, matchesSecurityAudit } from './AsterSecurityAudit';

const nativeAddons = [
  { id: 'word', kind: 'skill', name: 'Word Studio', description: 'Create an editable Word document (.docx) and review its local export.', available: (bridge: Bridge) => Boolean(bridge.exportWordDocument), Panel: WordStudio },
  { id: 'excel', kind: 'skill', name: 'Excel Studio', description: 'Create an editable workbook (.xlsx) with formats and summary formulas.', available: (bridge: Bridge) => Boolean(bridge.exportExcelWorkbook), Panel: ExcelStudio },
  { id: 'powerpoint', kind: 'skill', name: 'PowerPoint Studio', description: 'Create editable slides (.pptx) and review local export.', available: (bridge: Bridge) => Boolean(bridge.exportPowerPoint), Panel: PowerPointStudio },
  { id: 'gmail', kind: 'plugin', name: 'Gmail', description: 'Read selected messages in a dedicated Gmail session.', available: (bridge: Bridge) => Boolean(bridge.getGmailStatus && bridge.gmailAction), Panel: Gmail },
  { id: 'drive', kind: 'plugin', name: 'Google Drive', description: 'Browse and preview selected files without changing Drive.', available: (bridge: Bridge) => Boolean(bridge.getDriveStatus && bridge.driveAction), Panel: GoogleDrive },
  { id: 'calendar', kind: 'plugin', name: 'Google Calendar', description: 'Read the primary calendar agenda or busy intervals in an isolated read-only session.', available: (bridge: Bridge) => Boolean(bridge.getCalendarStatus && bridge.calendarAction), Panel: GoogleCalendar },
  { id: 'outlook', kind: 'plugin', name: 'Outlook Email', description: 'Read selected messages in a dedicated Outlook session.', available: (bridge: Bridge) => Boolean(bridge.getOutlookEmailStatus && bridge.outlookEmailAction), Panel: OutlookEmail },
] as const;
type NativeAddonId = (typeof nativeAddons)[number]['id'];

const draftFor = (kind: PackageKind): CustomizationDraft => ({ kind, slug: '', name: '', description: '', instructions: '' });
const packageCreators = { plugin: PluginCreator, skill: SkillCreator };
export function Customization({ bridge, locked, credentialValidated = false, onGenerationBound, onGenerationFinished, onNavigationBlockedChange }: { bridge: Bridge; locked: boolean; credentialValidated?: boolean; onGenerationBound?: (binding: GenerationBinding) => void; onGenerationFinished?: (result: GenerationFinished) => void; onNavigationBlockedChange?: (blocked: boolean) => void }) {
  const [kind, setKind] = useState<PackageKind>('skill');
  const [snapshot, setSnapshot] = useState<CustomizationSnapshot | null>(null);
  const [search, setSearch] = useState('');
  const [draft, setDraft] = useState<CustomizationDraft | null>(null);
  const [readOnly, setReadOnly] = useState(false);
  const [manager, setManager] = useState<'github' | 'blender' | 'slack' | 'obsidian' | NativeAddonId | null>(null);
  const accountOpen = manager === 'github';
  const [generationOpen, setGenerationOpen] = useState(false);
  const [generationBusy, setGenerationBusy] = useState(false);
  const managerOpener = useRef<HTMLButtonElement | null>(null);
  const localManager = useRef<HTMLElement | null>(null);
  const [connectorBusy, setConnectorBusy] = useState(false);
  const [creatorKind, setCreatorKind] = useState<PackageKind | null>(null);
  const creatorOpener = useRef<HTMLButtonElement | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('Loading the local catalogue…');
  const work = useRef(false);
  const mounted = useRef(false);
  const available = Boolean(bridge.getCustomization && bridge.getCustomizationPackage && bridge.saveCustomization && bridge.setCustomizationEnabled && bridge.importCustomization);
  const creatorOpen = creatorKind !== null;
  const Creator = creatorKind && packageCreators[creatorKind];
  const navigationBlocked = connectorBusy || busy || generationOpen || Boolean(manager) || creatorOpen || Boolean(draft && !readOnly);
  useLayoutEffect(() => {
    if (creatorOpen) return;
    const opener = creatorOpener.current;
    creatorOpener.current = null;
    if (!opener?.isConnected) return;
    if (!opener.disabled) opener.focus();
    else document.getElementById('customization-tab-' + kind)?.focus();
  }, [creatorOpen, kind]);
  useLayoutEffect(() => {
    if (manager) {
      if (manager !== 'github' && !nativeAddons.some(addon => addon.id === manager)) localManager.current?.focus();
      return;
    }
    const opener = managerOpener.current;
    managerOpener.current = null;
    if (opener?.isConnected && !opener.disabled) opener.focus();
  }, [manager]);
  // Keep the workspace guard in sync before an open editor can be painted.
  useLayoutEffect(() => { onNavigationBlockedChange?.(navigationBlocked); }, [navigationBlocked, onNavigationBlockedChange]);
  useEffect(() => () => { onNavigationBlockedChange?.(false); }, [onNavigationBlockedChange]);
  useEffect(() => {
    let disposed = false; mounted.current = true;
    if (!available) { setMessage('The local catalogue is unavailable in this host. Existing entries and preferences are unverified; this view made no catalogue change.'); return () => { mounted.current = false; }; }
    void bridge.getCustomization!().then(value => {
      if (disposed) return;
      if (!validCustomization(value)) throw new Error('catalogue_invalid');
      setSnapshot(value); setMessage('');
    }).catch(() => { if (!disposed) setMessage('The protected local catalogue is unavailable. Existing entries were not overwritten.'); });
    return () => { disposed = true; mounted.current = false; };
  }, [bridge, available]);
  async function action(operation: () => Promise<unknown>, success: string, changed = true, verifyCatalogue?: (value: CustomizationSnapshot) => boolean) {
    if (locked || generationOpen || manager || work.current || !snapshot || !available) return;
    work.current = true; setBusy(true); setMessage('');
    try {
      await operation();
      const value: unknown = await bridge.getCustomization!();
      if (!validCustomization(value) || value.revision < snapshot.revision || (changed && value.revision <= snapshot.revision) ||
          (verifyCatalogue && !verifyCatalogue(value))) throw new Error('catalogue_receipt_invalid');
      if (mounted.current) {
        setSnapshot(value);
        setDraft(null);
        if (creatorOpen) {
          setCreatorKind(null);
          if (creatorKind === 'plugin') setSearch('');
        }
        setMessage(value.revision === snapshot.revision ? 'No catalogue change was made.' : success);
      }
    } catch {
      if (mounted.current) { setSnapshot(null); setMessage('The catalogue change could not be verified. Nothing was retried; cancel any editor, then leave and reopen Addons to reload it.'); }
    } finally { work.current = false; if (mounted.current) setBusy(false); }
  }
  async function edit(entry: CustomizationEntry) {
    if (locked || navigationBlocked || work.current || !bridge.getCustomizationPackage || entry.availability === 'reference-unavailable') return;
    work.current = true; setBusy(true); setMessage('');
    try {
      const value: unknown = await bridge.getCustomizationPackage({ id: entry.id });
      if (!validCustomizationPackage(value) || value.id !== entry.id || value.kind !== entry.kind || value.entryRevision !== entry.entryRevision || value.readOnly !== entry.readOnly) throw new Error('package_invalid');
      if (mounted.current) { setReadOnly(value.readOnly); setDraft({ kind: value.kind, slug: value.slug, name: value.name, description: value.description, instructions: value.instructions }); }
    } catch { if (mounted.current) setMessage('This immutable package revision could not be loaded. Nothing was changed.'); }
    finally { work.current = false; if (mounted.current) setBusy(false); }
  }
  const disabled = locked || connectorBusy || busy || generationBusy || Boolean(manager) || !available || !snapshot;
  const entries = snapshot?.entries.filter(entry => entry.kind === kind && `${entry.name} ${entry.description}`.toLocaleLowerCase('en-GB').includes(search.toLocaleLowerCase('en-GB'))) ?? [];
  const query = search.trim().toLocaleLowerCase('en-GB');
  const matchingNativeAddons = nativeAddons.filter(addon => addon.kind === kind &&
    `${addon.name} ${addon.description}`.toLocaleLowerCase('en-GB').includes(query));
  const activeNativeAddon = nativeAddons.find(addon => addon.id === manager);
  const showSecurityAudit = kind === 'skill' && matchesSecurityAudit(query);
  const showObsidian = kind === 'skill' && ('aster_obsidian local markdown vault'.includes(query));
  const showBlender = kind === 'plugin' && 'blender local test render'.includes(query);
  const showSlack = kind === 'plugin' && 'slack messaging channel'.includes(query);
  const slack = showSlack && <li className="package-card" key="native-slack">
    <span className="package-emblem" aria-hidden="true">⊕</span>
    <div className="package-copy"><strong>Slack</strong><p>Read and post messages in one verified Slack channel.</p>
      <small>{bridge.slackConnector ? 'Live operations disabled in the default build. An isolated preview requires a dedicated Slack bot.' : 'Unavailable from this host.'}</small></div>
    <button className="secondary-action" disabled={locked || busy || Boolean(manager) || !bridge.slackConnector}
      onClick={event => openManager('slack', event.currentTarget)}>Manage Slack</button>
  </li>;
  const obsidian = showObsidian && <li className="package-card" key="native-obsidian">
    <span className="package-emblem" aria-hidden="true">◇</span>
    <div className="package-copy"><strong>Aster_obsidian</strong><p>Manage notes in a local Markdown vault.</p><small><strong>Built-in skill</strong> · Nothing is sent to Meta.</small></div>
    <button className="secondary-action" disabled={locked || busy || Boolean(manager)}
      onClick={event => openManager('obsidian', event.currentTarget)}>Manage vault</button>
  </li>;
  const blender = showBlender && <li className="package-card" key="native-blender">
    <span className="package-emblem" aria-hidden="true">⊕</span>
    <div className="package-copy"><strong>Blender</strong><p>Render a built-in test scene using Blender installed on Windows.</p>
      <small>{bridge.renderBlenderPreview ? 'Built-in local connector. No account required.' : 'Unavailable from this host.'}</small></div>
    <button className="secondary-action" disabled={locked || busy || Boolean(manager) || !bridge.renderBlenderPreview}
      onClick={event => openManager('blender', event.currentTarget)}>Manage Blender</button>
  </li>;
  const editorActionsDisabled = disabled || generationOpen || creatorOpen || Boolean(draft);
  function openManager(next: NonNullable<typeof manager>, button: HTMLButtonElement) {
    if (navigationBlocked || work.current || locked) return;
    managerOpener.current = button;
    if (next === 'calendar') setMessage('');
    setManager(next);
  }
  function openCreator(next: PackageKind, opener: HTMLButtonElement) {
    if (kind !== next || editorActionsDisabled || work.current) return;
    creatorOpener.current = opener;
    setMessage('');
    setCreatorKind(next);
  }
  function hasCreatorIdentifier(slug: string) {
    return creatorKind !== null && (snapshot?.entries.some(entry => entry.id === creatorKind + ':' + slug) ?? false);
  }
  function saveCreatedPackage(packageDraft: CustomizationDraft) {
    if (creatorKind !== packageDraft.kind || !snapshot || !validCustomizationDraft(packageDraft) || hasCreatorIdentifier(packageDraft.slug)) return;
    const expectedRevision = snapshot.revision;
    const id = packageDraft.kind + ':' + packageDraft.slug;
    const matchesCreatedEntry = (value: CustomizationSnapshot) => value.entries.some(entry =>
      entry.id === id && entry.kind === packageDraft.kind &&
      entry.name === packageDraft.name && entry.description === packageDraft.description &&
      entry.availability === 'instructions-only' && !entry.readOnly && !entry.enabled &&
      entry.entryRevision === expectedRevision + 1,
    );
    const success = packageDraft.kind === 'skill'
      ? 'Skill saved to the Skills catalogue. It starts disabled.'
      : 'Plugin saved to the local catalogue. It starts disabled.';
    void action(async () => {
      const receipt = await bridge.saveCustomization!({ expectedRevision, package: packageDraft });
      if (!validCustomization(receipt) || receipt.revision !== expectedRevision + 1 ||
          !matchesCreatedEntry(receipt)) throw new Error('package_creation_receipt_invalid');
    }, success, true, matchesCreatedEntry);
  }
  function changeCategory(value: PackageKind) {
    if (locked || navigationBlocked || work.current) return;
    setKind(value); setDraft(null); setSearch('');
  }
  return <section className="customization-page" aria-labelledby="customization-heading">
    <aside className="customization-subrail" aria-label="Addons navigation"><h2>Addons</h2><div className="customization-tabs" role="tablist" aria-label="Addon categories" aria-orientation="vertical">{([['plugin','Plugins'],['skill','Skills']] as const).map(([value,label]) => <button key={value} id={`customization-tab-${value}`} role="tab" aria-selected={kind === value} tabIndex={kind === value ? 0 : -1} aria-controls="customization-content" disabled={locked || navigationBlocked} onClick={() => changeCategory(value)} onKeyDown={event => { if (['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home','End'].includes(event.key)) { event.preventDefault(); const next = event.key === 'Home' ? 'plugin' : event.key === 'End' ? 'skill' : value === 'skill' ? 'plugin' : 'skill'; changeCategory(next); if (!locked && !navigationBlocked) requestAnimationFrame(() => document.getElementById(`customization-tab-${next}`)?.focus()); } }}><span aria-hidden="true">{value === 'skill' ? '◇' : '⊕'}</span>{label}</button>)}</div><p>Local instruction packages and built-in connectors. No marketplace or arbitrary scripts.</p></aside>
    <div id="customization-content" className="customization-content" role="tabpanel" aria-labelledby={`customization-tab-${kind}`}><header className="customization-header"><div><h1 id="customization-heading">{kind === 'skill' ? 'Skills' : 'Plugins'}</h1><p>{kind === 'skill' ? 'Manage bounded task instructions without granting host authority.' : 'Manage inert packages and built-in connectors.'}</p></div><label><span className="visually-hidden">Search {kind === 'skill' ? 'skills' : 'plugins'}</span><input type="search" maxLength={256} value={search} disabled={locked || connectorBusy || busy || generationOpen || Boolean(manager) || creatorOpen} onChange={event => setSearch(event.target.value)} placeholder={`Search ${kind === 'skill' ? 'skills' : 'plugins'}`}/></label></header>
      <div className="settings-actions">
        {kind === 'plugin' ? (
          <button className="primary-action" disabled={editorActionsDisabled} onClick={event => openCreator('plugin', event.currentTarget)}>Plugin Creator</button>
        ) : (
          <button className="primary-action" disabled={editorActionsDisabled} onClick={event => openCreator('skill', event.currentTarget)}>Skill Creator</button>
        )}
        <button className="secondary-action" disabled={editorActionsDisabled} onClick={() => { setReadOnly(false); setDraft(draftFor(kind)); }}>Add {kind}</button>
        <button className="secondary-action" disabled={editorActionsDisabled} onClick={() => void action(() => bridge.importCustomization!({ expectedRevision: snapshot!.revision }), 'The reviewed inert package was imported. No script or MCP server was executed.', false)}>Import package in Windows</button>
        <button className="secondary-action" disabled={editorActionsDisabled || !credentialValidated || !bridge.generateCustomization} title={bridge.generateCustomization ? credentialValidated ? 'Generate an eligible draft through a separate exact native review; saving stays explicit.' : 'Configure and validate the OpenAI key in Usage before generation.' : 'Model-assisted generation is unavailable in this host.'} onClick={() => { setMessage(''); setGenerationOpen(true); }}>Generate with GPT-6 Luna</button>
      </div>
      <p className="customization-boundary">Imports use a bounded JSON package selected in Windows. Instructions are inert data; scripts, hooks, package installation and third-party MCP execution are unavailable. {!bridge.generateCustomization && 'Model-assisted generation is not available in this host.'}</p>
      {Creator ? (
        <Creator disabled={disabled} saving={busy} hasIdentifier={hasCreatorIdentifier} onSave={saveCreatedPackage} onCancel={() => setCreatorKind(null)}/>
      ) : generationOpen ? <GenerateCustomization bridge={bridge} kind={kind} locked={locked || busy || !credentialValidated} onBusyChange={setGenerationBusy} onBound={onGenerationBound} onFinished={onGenerationFinished} onClose={() => { setGenerationOpen(false); setGenerationBusy(false); }} onDraft={value => { setReadOnly(false); setDraft(value); setGenerationOpen(false); setGenerationBusy(false); setMessage('The model returned a completed bounded draft. Review every field and choose Save package revision separately; nothing was saved or enabled.'); }}/> : draft ? <form className="package-editor" onSubmit={event => { event.preventDefault(); if (!readOnly && snapshot && validCustomizationDraft(draft)) void action(() => bridge.saveCustomization!({ expectedRevision: snapshot.revision, package: { ...draft } }), 'A new immutable package revision was saved. No execution authority was granted.'); }}>
        <h4>{readOnly ? 'View immutable package' : draft.name ? 'Edit package revision' : `Create ${kind}`}</h4>
        <label>Package identifier<input value={draft.slug} readOnly={readOnly} disabled={disabled} onChange={event => setDraft({ ...draft, slug: event.target.value })}/></label><p>3–64 lowercase letters, digits and single hyphens, starting with a letter.</p>
        <label>Name<input value={draft.name} readOnly={readOnly} disabled={disabled} onChange={event => setDraft({ ...draft, name: event.target.value })}/></label><p>{scalarCount(draft.name)} / 80 characters · {utf8Bytes(draft.name)} / 320 bytes</p>
        <label>Description<input value={draft.description} readOnly={readOnly} disabled={disabled} onChange={event => setDraft({ ...draft, description: event.target.value })}/></label><p>{scalarCount(draft.description)} / 320 characters · {utf8Bytes(draft.description)} / 1,280 bytes</p>
        <label>Instructions<textarea value={draft.instructions} readOnly={readOnly} rows={8} disabled={disabled} onChange={event => setDraft({ ...draft, instructions: event.target.value })}/></label><p>{scalarCount(draft.instructions)} / 12,000 characters · {utf8Bytes(draft.instructions)} / 48,000 bytes</p>
        <div className="settings-actions"><button className="secondary-action" type="button" disabled={busy} onClick={() => setDraft(null)}>{readOnly ? 'Close package view' : 'Cancel editor'}</button>{!readOnly && <button className="primary-action" type="submit" disabled={disabled || !validCustomizationDraft(draft)}>Save package revision</button>}</div>
      </form> : <div className="customization-catalogue"><h4>Local catalogue</h4>{entries.length || obsidian || blender || slack || showSecurityAudit || matchingNativeAddons.length ? <ul aria-label={`Local ${kind === 'skill' ? 'skills' : 'plugins'}`}>{entries.map(entry => [<li className="package-card" key={entry.id}>
        <span className="package-emblem" aria-hidden="true">{entry.kind === 'skill' ? '◇' : '⊕'}</span><div className="package-copy"><strong>{entry.name}</strong><p>{entry.description}</p><small>{entry.kind === 'skill' && /^aster[ _-]+obsidian$/i.test(entry.name.trim()) && <><strong>Local package</strong> · </>}{entry.availability === 'reference-unavailable' ? 'Owner reference not imported; no bundled redistribution claim.' : entry.availability === 'built-in-connector' ? 'Built-in connector preference; account connection is separate.' : entry.id === 'skill:aster-security-audit' ? 'Editable local copy; separate from the built-in guide.' : 'Inert instructions only; no script or MCP execution.'}</small></div>
        <label className="package-switch"><span className="visually-hidden">Enable {entry.name}</span><input type="checkbox" role="switch" checked={entry.enabled} disabled={disabled || entry.availability === 'reference-unavailable'} onChange={event => { const enabled = event.target.checked; if (snapshot) void action(() => bridge.setCustomizationEnabled!({ expectedRevision: snapshot.revision, id: entry.id, enabled }), enabled ? 'The catalogue preference was enabled. It does not connect an account or grant host authority.' : 'The catalogue preference was disabled.'); }}/></label>
        {entry.availability !== 'reference-unavailable' && entry.availability !== 'built-in-connector' && <button className="secondary-action" disabled={disabled} onClick={() => void edit(entry)}>{entry.readOnly ? 'View' : 'Edit'} {entry.name}</button>}
        {entry.availability === 'built-in-connector' && <button className="secondary-action" disabled={disabled || !bridge.getGitHubStatus} title={bridge.getGitHubStatus ? 'Manage the dedicated Aster GitHub App account in Windows.' : 'A qualified host account-management route is not available yet.'} onClick={event => openManager('github', event.currentTarget)}>Manage account</button>}
      </li>, entry.id === 'skill:aster-builder' ? obsidian : null])}
      {!entries.some(entry => entry.id === 'skill:aster-builder') && obsidian}
      {showSecurityAudit && <AsterSecurityAudit locked={locked || navigationBlocked}/>}
      {blender}{slack}{matchingNativeAddons.map(addon => <li className="package-card" key={addon.id}>
        <span className="package-emblem" aria-hidden="true">{addon.kind === 'skill' ? '◇' : '⊕'}</span>
        <div className="package-copy"><strong>{addon.name}</strong><p>{addon.description}</p>
          <small>{addon.kind === 'skill' ? 'Local only; export requires native review.' : 'Unavailable for live operations in the default build. Isolated connector preview only.'}</small></div>
        <button className="secondary-action" disabled={locked || navigationBlocked || (addon.kind === 'plugin' && !addon.available(bridge))}
          onClick={event => openManager(addon.id, event.currentTarget)}>{addon.kind === 'skill' ? 'Open ' + addon.name : addon.name}</button>
      </li>)}</ul> : <p>{snapshot ? query ? 'No matching addons.' : 'No packages in this category.' : 'Catalogue not available.'}</p>}</div>}
      {message && <p className="inline-state" role="status">{message}</p>}
      {accountOpen && <GitHubAccount bridge={bridge} locked={locked} onClose={() => setManager(null)}/>}
      {manager === 'blender' && <section className="package-editor" aria-label="Manage Blender" tabIndex={-1} ref={localManager}>
        <BlenderPreview bridge={bridge} locked={locked || connectorBusy} onWorking={setConnectorBusy}/>
        <button className="secondary-action" disabled={connectorBusy} onClick={() => setManager(null)}>Close Blender</button>
      </section>}
      {manager === 'slack' && bridge.slackConnector && <section className="package-editor" aria-label="Manage Slack" tabIndex={-1} ref={localManager}>
        <SlackPlugin connector={bridge.slackConnector} locked={locked} onWorking={setConnectorBusy} onClose={() => setManager(null)}/>
      </section>}
      {activeNativeAddon && <section className="package-editor" aria-label={activeNativeAddon.name + ' panel'} tabIndex={-1} ref={localManager}>
        <activeNativeAddon.Panel bridge={bridge} locked={locked} onClose={(disconnectUnconfirmed?: boolean) => {
          if (activeNativeAddon.id === 'calendar' && disconnectUnconfirmed) setMessage('Calendar view closed. Aster could not confirm disconnection.');
          setManager(null);
        }}/>
      </section>}
      {manager === 'obsidian' && <section className="package-editor" aria-label="Manage Aster_obsidian" tabIndex={-1} ref={localManager}>
        <VaultSettings bridge={bridge} locked={locked} onBusyChange={setConnectorBusy}/>
        <button className="secondary-action" disabled={connectorBusy} onClick={() => setManager(null)}>Close vault controls</button>
      </section>}
    </div>
  </section>;
}
