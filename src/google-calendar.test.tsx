import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { GoogleCalendar } from './GoogleCalendar';
import { baseline, fakeBridge } from './test-fixtures';
import userEvent from '@testing-library/user-event';
import { App } from './App';
import type { CalendarIntent, CalendarReply } from './calendar-ui';
afterEach(cleanup);

it('does not connect or query when the host disables Calendar', async () => {
  const calendarAction = vi.fn();
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus: async () => ({ state:'unavailable' }), calendarAction }} locked={false} onClose={() => {}}/>);
  await screen.findByText('This connector is disabled in the default build.');
  expect(screen.queryByRole('button', { name:'Connect Google Calendar' })).toBeNull();
  expect(calendarAction).not.toHaveBeenCalled();
});

it('shows bounded untrusted agenda titles as text, and disconnects on close', async () => {
  const closed = vi.fn();
  const calendarAction = vi.fn(async (intent:CalendarIntent):Promise<CalendarReply> => {
    if(intent.kind==='query') return {kind:'agenda',agenda:{events:[{title:'<img src=x onerror=alert(1)>',start:'2026-12-03',end:'2026-12-04',allDay:true,tentative:false}],incomplete:true}};
    return {kind:'status',status:{state:'disconnected'}};
  });
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus: async () => ({state:'connected',mode:'agenda',expiresIn:60}), calendarAction }} locked={false} onClose={closed}/>);
  await screen.findByText(/Connected to the selected Google account/);
  fireEvent.change(screen.getByLabelText('From date (inclusive)'),{target:{value:'2026-12-03'}});
  fireEvent.change(screen.getByLabelText('To date (exclusive)'),{target:{value:'2026-12-04'}});
  fireEvent.click(screen.getByRole('button',{name:'Review query in Windows'}));
  expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeTruthy();
  expect(document.querySelector('img[src="x"]')).toBeNull();
  expect(screen.getByText(/Partial results/)).toBeTruthy();
  fireEvent.click(screen.getByRole('button',{name:'Close Google Calendar'}));
  await waitFor(() => expect(closed).toHaveBeenCalledTimes(1));
  expect(calendarAction).toHaveBeenLastCalledWith({kind:'disconnect'});
});

it('late query output cannot overwrite a disconnect', async () => {
  let finish: (reply:CalendarReply)=>void = () => {};
  const deferred = new Promise<CalendarReply>(resolve => {finish=resolve;});
  const calendarAction = vi.fn((intent:CalendarIntent):Promise<CalendarReply> => intent.kind==='query' ? deferred : Promise.resolve({kind:'status',status:{state:'disconnected'}}));
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus:async()=>({state:'connected',mode:'availability',expiresIn:60}),calendarAction }} locked={false} onClose={()=>{}}/>);
  await screen.findByText(/Connected to the selected Google account/);
  fireEvent.change(screen.getByLabelText('From date (inclusive)'),{target:{value:'2026-12-03'}});
  fireEvent.change(screen.getByLabelText('To date (exclusive)'),{target:{value:'2026-12-04'}});
  fireEvent.click(screen.getByRole('button',{name:'Review query in Windows'}));
  fireEvent.click(screen.getByRole('button',{name:'Disconnect Google Calendar'}));
  await screen.findByText(/Disconnected locally/);
  await act(async () => { finish({kind:'availability',busy:[{start:'2026-12-03T12:00:00Z',end:'2026-12-03T13:00:00Z'}]}); await deferred; });
  await waitFor(()=>expect(screen.queryByRole('region',{name:'Calendar busy intervals'})).toBeNull());
});

it('clear availability first, then distinguish a provider calendar error from empty success', async () => {
  let queries = 0;
  const calendarAction = vi.fn(async (intent: CalendarIntent): Promise<CalendarReply> => {
    if (intent.kind !== 'query') throw new Error('unexpected intent');
    if (++queries === 1) return { kind: 'availability', busy: [] };
    throw 'calendar_availability_unverified';
  });
  const getCalendarStatus = async () => ({ state: 'connected', mode: 'availability', expiresIn: 60 } as const);
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus, calendarAction }} locked={false} onClose={()=>{}}/>);
  await screen.findByText(/Connected to the selected Google account/);
  fireEvent.change(screen.getByLabelText('From date (inclusive)'), { target: { value: '2026-12-03' } });
  fireEvent.change(screen.getByLabelText('To date (exclusive)'), { target: { value: '2026-12-04' } });
  fireEvent.click(screen.getByRole('button', { name: 'Review query in Windows' }));
  await screen.findByText(/Google returned no busy intervals/);
  fireEvent.click(screen.getByRole('button', { name: 'Review query in Windows' }));
  const warning = await screen.findByRole('alert');
  expect(warning.textContent).toMatch(/Do not assume the interval is free/);
  expect(screen.queryByText(/Google returned no busy intervals/)).toBeNull();
  expect(calendarAction).toHaveBeenCalledTimes(2);
});

it('opens Calendar only from Plugins, supports catalogue search and restores launcher focus', async () => {
  const { bridge } = fakeBridge(baseline);
  bridge.getCustomization = vi.fn(async () => ({ revision: 0, entries: [] }));
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  bridge.importCustomization = vi.fn();
  bridge.getCalendarStatus = vi.fn(async () => ({ state: 'unavailable' as const }));
  bridge.calendarAction = vi.fn(async ():Promise<CalendarReply> => ({kind:'status',status:{state:'unavailable'}}));
  render(<App bridge={bridge}/>);
  await userEvent.click(screen.getByRole('button', {name:'Settings'}));
  await userEvent.click(screen.getByRole('button', {name:'Addons'}));
  await userEvent.click(screen.getByRole('button', {name:'Open Addons workspace'}));
  expect(screen.queryByRole('button', {name:'Google Calendar'})).toBeNull();
  await userEvent.click(screen.getByRole('tab', {name:'Plugins'}));
  await screen.findByRole('button', {name:'Google Calendar'});
  const search=screen.getByRole('searchbox',{name:'Search plugins'});
  await userEvent.type(search,'no match');
  expect(screen.queryByRole('button',{name:'Google Calendar'})).toBeNull();
  await userEvent.clear(search);
  await userEvent.click(screen.getByRole('button',{name:'Google Calendar'}));
  await screen.findByRole('heading',{name:'Google Calendar'});
  await userEvent.click(screen.getByRole('button',{name:'Close Google Calendar'}));
  await waitFor(()=>expect(document.activeElement).toBe(screen.getByRole('button',{name:'Google Calendar'})));
});

it.each(['rejected transport', 'unconfirmed reply'] as const)('closes the Calendar view without claiming disconnection after %s', async failure => {
  const user = userEvent.setup();
  const { bridge } = fakeBridge(baseline);
  bridge.getCustomization = vi.fn(async () => ({ revision: 0, entries: [] }));
  bridge.getCustomizationPackage = vi.fn();
  bridge.saveCustomization = vi.fn();
  bridge.setCustomizationEnabled = vi.fn();
  bridge.importCustomization = vi.fn();
  bridge.getCalendarStatus = vi.fn(async () => ({ state: 'connected', mode: 'agenda', expiresIn: 60 } as const));
  bridge.calendarAction = vi.fn(async (): Promise<CalendarReply> => {
    if (failure === 'rejected transport') throw new Error('Synthetic host communication failure');
    return { kind: 'status', status: { state: 'connected', mode: 'agenda', expiresIn: 60 } };
  });
  render(<App bridge={bridge}/>);
  await user.click(screen.getByRole('button', { name: 'Settings' }));
  await user.click(screen.getByRole('button', { name: 'Addons' }));
  await user.click(screen.getByRole('button', { name: 'Open Addons workspace' }));
  await user.click(screen.getByRole('tab', { name: 'Plugins' }));
  const launcher = await screen.findByRole('button', { name: 'Google Calendar' });
  await user.click(launcher);
  await screen.findByText(/Connected to the selected Google account/);
  await user.click(screen.getByRole('button', { name: 'Close Google Calendar' }));

  await waitFor(() => expect(screen.queryByRole('heading', { name: 'Google Calendar' })).toBeNull());
  expect(screen.getByText('Calendar view closed. Aster could not confirm disconnection.')).toBeTruthy();
  expect(screen.queryByText(/Disconnected locally/)).toBeNull();
  expect(document.activeElement).toBe(launcher);
  expect(bridge.calendarAction).toHaveBeenCalledExactlyOnceWith({ kind: 'disconnect' });

  await user.click(launcher);
  await screen.findByText(/Connected to the selected Google account/);
  expect(bridge.getCalendarStatus).toHaveBeenCalledTimes(2);
  expect(screen.queryByText(/could not confirm disconnection/)).toBeNull();
});

it('can close the disabled Calendar when the disconnect call fails', async () => {
  const closed = vi.fn();
  const calendarAction = vi.fn().mockRejectedValue(new Error('Synthetic host communication failure'));
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus: async () => ({ state: 'unavailable' }), calendarAction }} locked={false} onClose={closed}/>);
  await screen.findByText('This connector is disabled in the default build.');
  await userEvent.click(screen.getByRole('button', { name: 'Close Google Calendar' }));
  await waitFor(() => expect(closed).toHaveBeenCalledExactlyOnceWith(true));
  expect(calendarAction).toHaveBeenCalledExactlyOnceWith({ kind: 'disconnect' });
});

it('keeps the view open when an explicit disconnect fails', async () => {
  const closed = vi.fn();
  const calendarAction = vi.fn().mockRejectedValue(new Error('Synthetic host communication failure'));
  render(<GoogleCalendar bridge={{ ...fakeBridge().bridge, getCalendarStatus: async () => ({ state: 'connected', mode: 'agenda', expiresIn: 60 }), calendarAction }} locked={false} onClose={closed}/>);
  await screen.findByText(/Connected to the selected Google account/);
  await userEvent.click(screen.getByRole('button', { name: 'Disconnect Google Calendar' }));
  expect(await screen.findByRole('alert')).toBeTruthy();
  expect(screen.queryByText(/Disconnected locally/)).toBeNull();
  expect(closed).not.toHaveBeenCalled();
});
