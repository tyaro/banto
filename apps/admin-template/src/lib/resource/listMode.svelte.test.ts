import { describe, expect, it } from 'vitest';
import { ListModeState } from './listMode.svelte';

describe('ListModeState (#1366: a link shows the server grid without saving it)', () => {
	it("stores the user's own mode, as before", () => {
		const state = new ListModeState('client');
		expect([state.shown, state.toSave]).toEqual(['client', 'client']);
		state.choose('server');
		expect([state.shown, state.toSave]).toEqual(['server', 'server']);
	});

	it('a link shows the server grid and stores nothing', () => {
		const state = new ListModeState('client');
		state.showServerForLink();
		expect(state.shown).toBe('server');
		expect(state.toSave).toBeNull();
		// A second link while it is shown: still not the user's choice.
		state.showServerForLink();
		expect(state.toSave).toBeNull();
	});

	it('stores again from the moment the user picks a mode - the one on screen too', () => {
		const state = new ListModeState('client');
		state.showServerForLink();
		state.choose('server');
		expect([state.shown, state.toSave]).toEqual(['server', 'server']);

		const other = new ListModeState('client');
		other.showServerForLink();
		other.choose('client');
		expect([other.shown, other.toSave]).toEqual(['client', 'client']);
	});

	it('a link to a list already on the server grid changes nothing', () => {
		const state = new ListModeState('server');
		state.showServerForLink();
		expect([state.shown, state.toSave]).toEqual(['server', 'server']);
	});
});
