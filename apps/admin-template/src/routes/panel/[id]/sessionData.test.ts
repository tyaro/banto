/**
 * Issue #1128 (review of PR #1132): a panel window's data is tied to the
 * session generation it was read in - another session never sees it.
 */
import { describe, expect, it, vi } from 'vitest';
import { createSessionData } from './sessionData';

function setup() {
	let made = 0;
	const create = vi.fn(() => ({ name: `data-${(made += 1)}`, rows: [] as string[] }));
	const dispose = vi.fn();
	return { create, dispose, data: createSessionData(create, dispose) };
}

describe('createSessionData (#1128)', () => {
	it('the same generation keeps its data', () => {
		const { create, dispose, data } = setup();
		const first = data.of(3);
		first.rows.push('row of user A');
		expect(data.of(3)).toBe(first);
		expect(create).toHaveBeenCalledTimes(1);
		expect(dispose).not.toHaveBeenCalled();
	});

	it('another generation gets new, empty data, and the old one is disposed first', () => {
		const { create, dispose, data } = setup();
		const first = data.of(3);
		first.rows.push('row of user A');

		const second = data.of(5);
		expect(second).not.toBe(first);
		expect(second.rows).toEqual([]);
		expect(dispose).toHaveBeenCalledExactlyOnceWith(first);
		expect(dispose.mock.invocationCallOrder[0]).toBeLessThan(create.mock.invocationCallOrder[1]);
	});

	it('a generation that comes back does not get its old data back', () => {
		const { data } = setup();
		const first = data.of(3);
		data.of(5);
		expect(data.of(3)).not.toBe(first);
	});

	it('drop() disposes what is held, once, and the next session starts empty', () => {
		const { dispose, data } = setup();
		const first = data.of(3);
		data.drop();
		data.drop();
		expect(dispose).toHaveBeenCalledExactlyOnceWith(first);
		expect(data.of(3)).not.toBe(first);
	});

	it('drop() with nothing held does nothing', () => {
		const { create, dispose, data } = setup();
		data.drop();
		expect(create).not.toHaveBeenCalled();
		expect(dispose).not.toHaveBeenCalled();
	});
});
