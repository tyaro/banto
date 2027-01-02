import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createCountLinkAnnouncement, SAY_AFTER_MS } from './countLinkAnnouncement';

const url = (path: string): URL => new URL(path, 'http://app.test');
const move = (from: string, to: string, type = 'link') => ({
	type,
	from: { url: url(from) },
	to: { url: url(to) }
});
const VIEW = '/items?view=low-stock';
const TEXT = 'Items, 3 low';
const CLICK = {
	button: 0,
	ctrlKey: false,
	metaKey: false,
	shiftKey: false,
	altKey: false,
	defaultPrevented: false
};

describe('createCountLinkAnnouncement', () => {
	let said = '';
	let announcement: ReturnType<typeof createCountLinkAnnouncement>;
	const press = (event: Partial<typeof CLICK> = {}): void =>
		announcement.pressed({ ...CLICK, ...event }, url(VIEW).href, TEXT);
	const wait = (): void => void vi.advanceTimersByTime(SAY_AFTER_MS);
	const go = (from: string, to: string, type?: string): void => {
		announcement.leaving(move(from, to, type));
		announcement.arrived(move(from, to, type));
		wait();
	};

	beforeEach(() => {
		vi.useFakeTimers();
		said = '';
		announcement = createCountLinkAnnouncement((text) => (said = text));
	});
	afterEach(() => vi.useRealTimers());

	it('says the count once the same page shows it, and again when pressed again', () => {
		press();
		announcement.leaving(move('/items', VIEW));
		wait();
		expect(said).toBe('');
		announcement.arrived(move('/items', VIEW));
		wait();
		expect(said).toBe(TEXT);

		press();
		announcement.leaving(move(VIEW, VIEW));
		expect(said).toBe('');
		announcement.arrived(move(VIEW, VIEW));
		wait();
		expect(said).toBe(TEXT);
	});

	it('leaves a move from another page to the title', () => {
		press();
		go('/dashboard', VIEW);
		expect(said).toBe('');
	});

	it.each([
		{ ctrlKey: true },
		{ metaKey: true },
		{ shiftKey: true },
		{ altKey: true },
		{ button: 1 },
		{ defaultPrevented: true }
	])('a press that does not open it here (%o) says nothing, now or later', (event) => {
		press(event);
		go('/items', VIEW, 'popstate');
		go('/items', VIEW);
		expect(said).toBe('');
	});

	it('a move that was called off is not said by a later one to the same URL', () => {
		press();
		announcement.leaving(move('/items', VIEW)); // ... and cancelled: no `arrived`
		go('/items', VIEW, 'popstate');
		expect(said).toBe('');
		go('/items', VIEW);
		expect(said).toBe('');
	});

	it('going back to the URL is not the press, even when nothing came of that', () => {
		press();
		go('/items', VIEW, 'popstate');
		expect(said).toBe('');
	});

	it('another move that begins meanwhile keeps it quiet', () => {
		press();
		announcement.leaving(move('/items', VIEW));
		announcement.arrived(move('/items', VIEW));
		announcement.leaving(move(VIEW, '/users')); // within the delay
		wait();
		expect(said).toBe('');
	});

	it('says nothing after stop', () => {
		press();
		announcement.leaving(move('/items', VIEW));
		announcement.arrived(move('/items', VIEW));
		announcement.stop();
		wait();
		expect(said).toBe('');
	});
});
