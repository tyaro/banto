import { describe, expect, it, vi } from 'vitest';
import { refuseStrayFileDrop } from './fileDropGuard.js';

function drag(types: string[], target: object = { tagName: 'DIV' }, handled = false) {
	const preventDefault = vi.fn();
	const dataTransfer = { types, dropEffect: 'copy' };
	refuseStrayFileDrop({
		dataTransfer,
		target,
		defaultPrevented: handled,
		preventDefault
	} as unknown as DragEvent);
	return { prevented: preventDefault.mock.calls.length > 0, dropEffect: dataTransfer.dropEffect };
}

const untouched = { prevented: false, dropEffect: 'copy' };

describe('refuseStrayFileDrop', () => {
	it('refuses a file dragged over nothing that takes it', () => {
		expect(drag(['Files'])).toEqual({ prevented: true, dropEffect: 'none' });
	});

	it('leaves a drop target, a file input and a text drag alone', () => {
		expect(drag(['Files'], { tagName: 'DIV' }, true)).toEqual(untouched);
		expect(drag(['Files'], { tagName: 'INPUT', type: 'file' })).toEqual(untouched);
		expect(drag(['text/plain'])).toEqual(untouched);
	});
});
