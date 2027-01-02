import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createCountLinkAnnouncement, SAY_AFTER_MS } from './countLinkAnnouncement';

const url = (path: string): URL => new URL(path, 'http://app.test');
const move = (from: string, to: string) => ({ from: { url: url(from) }, to: { url: url(to) } });
const VIEW = '/items?view=low-stock';
const TEXT = 'Items, 3 low';

describe('createCountLinkAnnouncement', () => {
	let said = '';
	let announcement: ReturnType<typeof createCountLinkAnnouncement>;
	const press = (): void => announcement.expect(url(VIEW).href, TEXT);
	const finish = (from: string, to: string): void => {
		announcement.navigated(move(from, to));
		vi.advanceTimersByTime(SAY_AFTER_MS);
	};

	beforeEach(() => {
		vi.useFakeTimers();
		said = '';
		announcement = createCountLinkAnnouncement((text) => (said = text));
	});
	afterEach(() => vi.useRealTimers());

	it('says the count once the same page shows it, and again when pressed again', () => {
		press();
		expect(said).toBe('');
		finish('/items', VIEW);
		expect(said).toBe(TEXT);

		press();
		announcement.navigated(move(VIEW, VIEW));
		expect(said).toBe('');
		vi.advanceTimersByTime(SAY_AFTER_MS);
		expect(said).toBe(TEXT);
	});

	it('leaves a move from another page to the title', () => {
		press();
		finish('/dashboard', VIEW);
		expect(said).toBe('');
	});

	it('says nothing for another move, and forgets the press', () => {
		press();
		finish('/items', '/items?view=other');
		expect(said).toBe('');
		finish('/items', VIEW);
		expect(said).toBe('');
	});

	it('says nothing after stop, or once a later move began', () => {
		press();
		announcement.navigated(move('/items', VIEW));
		finish(VIEW, '/users');
		expect(said).toBe('');

		press();
		announcement.navigated(move('/items', VIEW));
		announcement.stop();
		vi.advanceTimersByTime(SAY_AFTER_MS);
		expect(said).toBe('');
	});
});
