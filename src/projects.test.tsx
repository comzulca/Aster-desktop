import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { baseline, fakeBridge, saved } from './test-fixtures';
import type { ProjectSnapshot } from './types';

const atlas = 'a'.repeat(32);
const first = 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb';
const second = 'c'.repeat(32);
const empty: ProjectSnapshot = { revision: 0, projects: [], assignments: {} };
const created: ProjectSnapshot = { revision: 1, projects: [{ id: atlas, name: 'Atlas' }], assignments: {} };

afterEach(cleanup);

describe('local Projects sidebar', () => {
  it('replaces the lead sidebar label and creates an encrypted-host project through the plus control', async () => {
    const { bridge } = fakeBridge();
    bridge.listProjects = vi.fn(async () => empty);
    bridge.createProject = vi.fn(async () => created);
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    const projects = screen.getByRole('region', { name: 'Projects' });
    expect(await within(projects).findByText('No projects')).toBeTruthy();
    expect(projects.previousElementSibling?.querySelector('img')?.alt).toBe('Aster AI');
    expect(projects.nextElementSibling).toBe(screen.getByRole('navigation', { name: 'Saved conversations' }));
    expect(screen.queryByText('No saved conversations yet.')).toBeNull();
    expect(screen.queryByRole('button', { name: 'New conversation' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Search conversations' })).toBeNull();
    const plus = within(projects).getByRole('button', { name: 'Create project' });
    await user.click(plus);
    const form = within(projects).getByRole('form', { name: 'New project' });
    const name = within(form).getByRole('textbox', { name: 'Project name' });
    expect(document.activeElement).toBe(name);
    await user.type(name, ' Atlas ');
    await user.click(within(form).getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(within(projects).getByRole('button', { name: 'Atlas' }).getAttribute('aria-pressed')).toBe('true'));
    expect(document.activeElement).toBe(plus);
    expect(bridge.createProject).toHaveBeenCalledExactlyOnceWith({ expectedRevision: 0, name: 'Atlas' });
    expect(bridge.createConversation).not.toHaveBeenCalled();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it('cancels on Escape and rejects duplicate names without writing', async () => {
    const { bridge } = fakeBridge();
    bridge.listProjects = vi.fn(async () => created);
    bridge.createProject = vi.fn(async () => created);
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await screen.findByRole('button', { name: 'Atlas' });
    expect(within(screen.getByRole('navigation', { name: 'Saved conversations' })).getByText('No saved conversations yet.')).toBeTruthy();
    const plus = screen.getByRole('button', { name: 'Create project' });
    await user.click(plus);
    await user.type(screen.getByRole('textbox', { name: 'Project name' }), 'atlas');
    await user.click(screen.getByRole('button', { name: 'Create' }));
    expect(screen.getByRole('alert').textContent).toContain('already exists');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('form', { name: 'New project' })).toBeNull();
    expect(document.activeElement).toBe(plus);
    expect(bridge.createProject).not.toHaveBeenCalled();
  });

  it('filters existing history and assigns only the selected saved conversation on explicit save', async () => {
    const { bridge } = fakeBridge(baseline, [saved(first, 'Draft for Atlas', 2), saved(second, 'Unrelated chat')]);
    bridge.listProjects = vi.fn(async () => created);
    bridge.assignConversationProject = vi.fn(async () => ({ ...created, revision: 2, assignments: { [first]: atlas } }));
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    const history = screen.getByRole('navigation', { name: 'Saved conversations' });
    await within(history).findByRole('button', { name: /Draft for Atlas/ });
    await user.click(within(history).getByRole('button', { name: /Draft for Atlas/ }));
    await user.click(await screen.findByRole('button', { name: 'Manage project assignment' }));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Project for this conversation' }), atlas);
    expect(bridge.assignConversationProject).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Save assignment' }));
    await screen.findByText('Conversation assigned to project.');
    expect(bridge.assignConversationProject).toHaveBeenCalledExactlyOnceWith({ expectedRevision: 1, conversationId: first, projectId: atlas });
    await user.click(screen.getByRole('button', { name: 'Atlas' }));
    expect(within(history).getByRole('button', { name: /Draft for Atlas/ })).toBeTruthy();
    expect(within(history).queryByRole('button', { name: /Unrelated chat/ })).toBeNull();
    expect(screen.queryByText('All conversations')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Atlas' }));
    expect(within(history).getByRole('button', { name: /Unrelated chat/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Clear project filter' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Atlas' }));
    const projectToggle = screen.getByRole('button', { name: 'Projects' });
    await user.click(projectToggle);
    expect(projectToggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByRole('button', { name: 'Atlas' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Clear project filter' }));
    expect(document.activeElement).toBe(projectToggle);
    expect(within(history).getByRole('button', { name: /Unrelated chat/ })).toBeTruthy();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it.each([
    ['project_assignment_capacity', 'There is no available project assignment slot.'],
    ['project_journal_capacity', 'The Projects journal has reached its write limit.'],
  ])('distinguishes %s without automatically repeating or refreshing the write', async (code, notice) => {
    const { bridge } = fakeBridge(baseline, [saved(first, 'Synthetic chat')]);
    bridge.listProjects = vi.fn(async () => created);
    bridge.assignConversationProject = vi.fn(async () => { throw code; });
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await user.click(await screen.findByRole('button', { name: /Synthetic chat/ }));
    await user.click(await screen.findByRole('button', { name: 'Manage project assignment' }));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Project for this conversation' }), atlas);
    await user.click(screen.getByRole('button', { name: 'Save assignment' }));
    expect((await screen.findByRole('alert')).textContent).toContain(notice);
    expect(bridge.assignConversationProject).toHaveBeenCalledOnce();
    expect(bridge.listProjects).toHaveBeenCalledOnce();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it('can open and then close title search from the compact sidebar without leaving a filter behind', async () => {
    const { bridge } = fakeBridge(baseline, [saved(first, 'Atlas log'), saved(second, 'Luna log')]);
    bridge.listProjects = vi.fn(async () => empty);
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    const history = screen.getByRole('navigation', { name: 'Saved conversations' });
    await within(history).findByRole('button', { name: /Atlas log/ });
    await user.keyboard('{Control>}k{/Control}');
    const field = await screen.findByRole('searchbox', { name: 'Search saved conversations' });
    await waitFor(() => expect(document.activeElement).toBe(field));
    await user.type(field, 'Atlas');
    expect(within(history).getAllByRole('button')).toHaveLength(1);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('searchbox', { name: 'Search saved conversations' })).toBeNull();
    expect(within(history).getAllByRole('button')).toHaveLength(2);
    expect(document.activeElement).toBe(history);
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });
});

describe('explicit read-only Projects recovery', () => {
  it('reopens the catalogue after initial and repeated temporary read failures', async () => {
    const { bridge } = fakeBridge();
    bridge.listProjects = vi.fn(async () => created)
      .mockRejectedValueOnce('state_unavailable').mockRejectedValueOnce('state_unavailable');
    bridge.createProject = vi.fn();
    bridge.assignConversationProject = vi.fn();
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await screen.findByText(/Projects could not be loaded/);
    const refresh = screen.getByRole('button', { name: 'Refresh Projects' });
    await user.click(refresh);
    await screen.findByText(/Projects could not be refreshed/);
    await user.click(refresh);
    await screen.findByRole('button', { name: 'Atlas' });
    expect(screen.queryByText(/Projects could not be refreshed/)).toBeNull();
    expect(bridge.listProjects).toHaveBeenCalledTimes(3);
    expect(bridge.createProject).not.toHaveBeenCalled();
    expect(bridge.assignConversationProject).not.toHaveBeenCalled();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it.each(['failed', 'malformed'] as const)('keeps the selected project and blocks writes after a %s refresh', async failure => {
    const { bridge } = fakeBridge(baseline, [saved(first, 'Synthetic assigned', 2), saved(second, 'Synthetic unrelated')]);
    const view: ProjectSnapshot = { ...created, assignments: { [first]: atlas } };
    const read = vi.fn(async () => view).mockResolvedValueOnce(view);
    if (failure === 'failed') read.mockRejectedValueOnce('state_unavailable');
    else read.mockResolvedValueOnce({ ...view, assignments: { [first]: second } });
    bridge.listProjects = read;
    bridge.createProject = vi.fn();
    bridge.assignConversationProject = vi.fn();
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    const nav = screen.getByRole('navigation', { name: 'Saved conversations' });
    await user.click(await screen.findByRole('button', { name: 'Atlas' }));
    expect(within(nav).queryByRole('button', { name: /Synthetic unrelated/ })).toBeNull();
    const refresh = screen.getByRole('button', { name: 'Refresh Projects' });
    await user.click(refresh);
    await screen.findByText(/last verified view is out of date/);
    expect(screen.getByRole('button', { name: 'Atlas' }).getAttribute('aria-pressed')).toBe('true');
    expect(within(nav).getByRole('button', { name: /Synthetic assigned/ })).toBeTruthy();
    expect(within(nav).queryByRole('button', { name: /Synthetic unrelated/ })).toBeNull();
    expect((screen.getByRole('button', { name: 'Create project' }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Manage project assignment' }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(refresh);
    await screen.findByText('Projects refreshed.');
    expect(within(nav).queryByRole('button', { name: /Synthetic unrelated/ })).toBeNull();
    expect((screen.getByRole('button', { name: 'Create project' }) as HTMLButtonElement).disabled).toBe(false);
    expect(bridge.createProject).not.toHaveBeenCalled();
    expect(bridge.assignConversationProject).not.toHaveBeenCalled();
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it('reads an already-applied assignment after a lost save receipt without resubmitting it', async () => {
    const { bridge } = fakeBridge(baseline, [saved(first, 'Synthetic chat')]);
    const committed: ProjectSnapshot = { ...created, revision: 2, assignments: { [first]: atlas } };
    bridge.listProjects = vi.fn(async () => committed).mockResolvedValueOnce(created)
      .mockRejectedValueOnce('state_unavailable');
    bridge.assignConversationProject = vi.fn(async () => { throw 'state_unavailable'; });
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await user.click(await screen.findByRole('button', {name: /Synthetic chat/}));
    await user.click(await screen.findByRole('button', {name: 'Manage project assignment'}));
    await user.selectOptions(screen.getByRole('combobox', {name: 'Project for this conversation'}), atlas);
    await user.click(screen.getByRole('button', {name: 'Save assignment'}));
    await screen.findByText(/Select Refresh Projects before making another change/);
    await user.click(screen.getByRole('button', {name: 'Refresh Projects'}));
    await screen.findByText('Projects refreshed.');
    await user.click(screen.getByRole('button', {name: 'Manage project assignment'}));
    expect((screen.getByRole('combobox', {name: 'Project for this conversation'}) as HTMLSelectElement).value).toBe(atlas);
    expect(bridge.assignConversationProject).toHaveBeenCalledTimes(1);
    expect(bridge.listProjects).toHaveBeenCalledTimes(3);
    expect(bridge.sendMessage).not.toHaveBeenCalled();
  });

  it('does not let a late initial read overwrite a newer explicit refresh', async () => {
    const { bridge } = fakeBridge();
    let settle!: (snapshot: ProjectSnapshot) => void;
    const latest = { ...created, revision: 2, projects: [{id: atlas, name:'Latest'}] };
    const read = vi.fn(async () => latest).mockImplementationOnce(() => new Promise(resolve => { settle = resolve; }));
    bridge.listProjects = read;
    const user = userEvent.setup();
    render(<App bridge={bridge}/>);
    await user.click(await screen.findByRole('button', {name: 'Refresh Projects'}));
    await screen.findByRole('button', {name: 'Latest'});
    await act(async () => settle(created));
    expect(screen.getByRole('button', {name:'Latest'})).toBeTruthy();
    expect(screen.queryByRole('button', {name:'Atlas'})).toBeNull();
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('ignores an older in-flight read after a replacement bridge', async () => {
    const { bridge } = fakeBridge();
    const next = fakeBridge().bridge;
    let settle!: (snapshot: ProjectSnapshot) => void;
    bridge.listProjects = vi.fn(async () => created).mockImplementationOnce(async () => created)
      .mockImplementationOnce(() => new Promise(resolve => { settle = resolve; }));
    next.listProjects = vi.fn(async () => ({...created, projects: [{id: atlas, name:'Updated'}]}));
    const user = userEvent.setup();
    const view = render(<App bridge={bridge}/>);
    await screen.findByRole('button', {name: 'Atlas'});
    await user.click(screen.getByRole('button', {name: 'Refresh Projects'}));
    expect((screen.getByRole('button', {name:'Refresh Projects'}) as HTMLButtonElement).disabled).toBe(true);
    view.rerender(<App bridge={next}/>);
    await screen.findByRole('button', {name:'Updated'});
    settle(created);
    await waitFor(() => expect((screen.getByRole('button', {name:'Refresh Projects'}) as HTMLButtonElement).disabled).toBe(false));
    expect(screen.queryByRole('button', {name:'Atlas'})).toBeNull();
  });
});
