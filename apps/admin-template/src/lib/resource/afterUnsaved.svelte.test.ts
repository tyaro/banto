import { describe, expect, it } from 'vitest';
import { createAfterUnsaved } from './afterUnsaved.svelte';

describe('createAfterUnsaved', () => {
	it('is pending while any panel holds something', () => {
		const unsaved = createAfterUnsaved();
		expect(unsaved.pending).toBe(false);
		unsaved.set('comments', true);
		unsaved.set('notes', true);
		unsaved.set('comments', false);
		expect(unsaved.pending).toBe(true);
		unsaved.set('notes', false);
		expect(unsaved.pending).toBe(false);
	});

	it('tells what was sent from what was not', () => {
		const unsaved = createAfterUnsaved();
		unsaved.set('comments', true);
		expect(unsaved.sending).toBe(false);
		// Sent, and the field emptied meanwhile: still to be waited for.
		unsaved.set('comments', false, true);
		unsaved.set('notes', true);
		expect([unsaved.pending, unsaved.sending]).toEqual([true, true]);
		unsaved.set('comments', false, false);
		expect([unsaved.pending, unsaved.sending]).toEqual([true, false]);
	});

	it('forgets everything when the panels go away', () => {
		const unsaved = createAfterUnsaved();
		unsaved.set('comments', true);
		unsaved.clear();
		expect(unsaved.pending).toBe(false);
		// The panels may come back and hold something again.
		unsaved.set('comments', true);
		expect(unsaved.pending).toBe(true);
	});

	it('stays empty once the record is gone', () => {
		const unsaved = createAfterUnsaved();
		unsaved.set('comments', true);
		unsaved.close();
		expect(unsaved.pending).toBe(false);
		// The panel is still on screen and reports again: nothing to ask about.
		unsaved.set('comments', true);
		expect(unsaved.pending).toBe(false);
	});
});
