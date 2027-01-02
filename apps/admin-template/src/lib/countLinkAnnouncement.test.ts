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
	const press = (event: Partial<typeof CLICK> = {}, to = VIEW, text = TEXT): void =>
		announcement.pressed({ ...CLICK, ...event }, url(to).href, text);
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

	// SvelteKit calls no `beforeNavigate` for a link pressed while a move is under way, nor for a redirect.
	it.each(['/users', '/items?view=other'])('a move overtaken by one to %s is not said', (to) => {
		press();
		announcement.leaving(move('/items', VIEW));
		announcement.arrived(move('/items', to));
		wait();
		expect(said).toBe('');
		go('/items', VIEW);
		expect(said).toBe('');
	});

	it('a second count pressed while the first is under way: only the one that arrived is said', () => {
		press();
		announcement.leaving(move('/items', VIEW));
		press({}, '/items?view=late', 'Items, 2 late');
		announcement.arrived(move('/items', '/items?view=late'));
		wait();
		expect(said).toBe('Items, 2 late');
		go('/items?view=late', VIEW);
		expect(said).toBe('');
	});

	it('a press within the delay takes the place of what was about to be said', () => {
		press();
		announcement.leaving(move('/items', VIEW));
		announcement.arrived(move('/items', VIEW));
		press({}, '/items?view=late', 'Items, 2 late');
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
