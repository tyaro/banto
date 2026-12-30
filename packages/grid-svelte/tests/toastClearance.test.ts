// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { keepToastsClear } from '../src/toastClearance';

const read = () => document.documentElement.style.getPropertyValue('--banto-toast-avoid-bottom');

function barAt(top: number, height = 40): HTMLElement {
	const bar = document.createElement('div');
	bar.getBoundingClientRect = () => ({ top, height }) as DOMRect;
	document.body.append(bar);
	return bar;
}

describe('keepToastsClear', () => {
	afterEach(() => {
		vi.restoreAllMocks();
		vi.useRealTimers();
		document.body.replaceChildren();
	});

	const setUp = () => {
		vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] });
		vi.spyOn(document.documentElement, 'clientHeight', 'get').mockReturnValue(800);
	};

	it('reserves up to the highest bar in the lower half, and drops it with the last bar', () => {
		setUp();
		const low = keepToastsClear(barAt(740));
		const high = keepToastsClear(barAt(600));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('200px');
		high.destroy();
		expect(read()).toBe('60px');
		low.destroy();
		expect(read()).toBe('');
	});

	it('ignores a bar out of view or in the upper half, and follows a scroll', () => {
		setUp();
		let top = 900;
		const bar = barAt(0);
		bar.getBoundingClientRect = () => ({ top, height: 40 }) as DOMRect;
		const action = keepToastsClear(bar);
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('');
		top = 100;
		window.dispatchEvent(new Event('scroll'));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('');
		top = 700;
		window.dispatchEvent(new Event('scroll'));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('100px');
		action.destroy();
	});

	it('counts a bar across the middle, but not one with no room for a toast above it', () => {
		setUp();
		const across = keepToastsClear(barAt(380, 110));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('420px');
		across.destroy();
		const above = keepToastsClear(barAt(280, 110));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('');
		above.destroy();
		const noRoom = keepToastsClear(barAt(60, 400));
		vi.advanceTimersToNextFrame();
		expect(read()).toBe('');
		noRoom.destroy();
	});
});
