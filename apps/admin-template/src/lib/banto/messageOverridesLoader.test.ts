/**
 * The start-up read of the message overrides and its stored copy (ADR-0044
 * decision 4). The two acceptance conditions of the ADR are the tests marked
 * "ADR": a copy for other keys/placeholders is not used, and a reset is not
 * undone by an older copy.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AddedLanguage, MessageOverrideDelivery } from './messageOverrides';
import {
	loadMessageOverrides,
	MESSAGE_OVERRIDES_TIMEOUT_MS,
	messageOverridesCopyKey,
	messagesChoiceRequested,
	STANDARD_MESSAGES_KEY,
	standardMessagesRequested,
	urlWithoutMessagesChoice,
	urlWithoutTrialChoice,
	type LoadMessageOverridesOptions
} from './messageOverridesLoader';

const tauri = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
// Only a trial asks for the credential and the session (`messageTrial.ts`): an
// administrator is signed in until a test says otherwise (`signedIn.who`).
const signedIn = vi.hoisted(() => ({
	who: { id: '1', name: 'Admin', role: 'admin', accountId: 'uid-1' } as {
		id: string;
		name: string;
		role: string;
		accountId: string;
	} | null,
	controller: null as { resolve(): Promise<unknown> } | null
}));
const ADMIN = signedIn.who;
// What loads the page again after a trial ended with its session (it waits for SvelteKit's navigation).
const trialReload = vi.hoisted(() => ({ reloadWhenSettled: vi.fn() }));
vi.mock('./messageTrialReload', () => trialReload);
vi.mock('@banto/admin-core', async (importOriginal) => {
	const actual = await importOriginal<typeof import('@banto/admin-core')>();
	const revision = '1.0' as ReturnType<
		import('@banto/admin-core').AuthProvider['credentialRevision']
	>;
	const controller = actual.createSessionController(
		{
			login: async () => ({ success: true }),
			logout: async () => {},
			resolve: async () =>
				signedIn.who === null
					? { status: 'none', checked: revision, current: revision }
					: {
							status: 'active',
							checked: revision,
							current: revision,
							identity: { ...signedIn.who }
						},
			credentialRevision: () => revision,
			onCredentialChanged: () => () => {}
		},
		{ onNone: () => {}, onActive: () => {} }
	);
	signedIn.controller = controller;
	return {
		...actual,
		getAuthProvider: () => ({ getToken: () => null }),
		getSessionController: () => controller
	};
});

const FP = 'a'.repeat(64);
const OTHER_FP = 'b'.repeat(64);
const KEY = 'copy';
const SAVE = { ja: { 'common.save': '保管' } };

function memoryStorage(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return {
		data,
		getItem: (key: string) => data.get(key) ?? null,
		setItem: (key: string, value: string) => void data.set(key, value),
		removeItem: (key: string) => void data.delete(key),
		key: (index: number) => [...data.keys()][index] ?? null,
		get length() {
			return data.size;
		}
	};
}
const copiesOf = (storage: ReturnType<typeof memoryStorage>) =>
	[...storage.data]
		.filter(([key]) => key.startsWith(`${KEY}#`))
		.map(([, value]) => JSON.parse(value) as MessageOverrideDelivery);
/** The only stored copy. */
const copyOf = (storage: ReturnType<typeof memoryStorage>) => {
	const copies = copiesOf(storage);
	expect(copies).toHaveLength(1);
	return copies[0];
};
const stored = (
	delivery: Omit<MessageOverrideDelivery, 'languages'> & { languages?: readonly AddedLanguage[] }
) => memoryStorage({ [`${KEY}#earlier`]: JSON.stringify(delivery) });

/** Runs one load; `applied` is what the page ends up with (`undefined` = never called). */
async function load(
	options: Partial<LoadMessageOverridesOptions> & Pick<LoadMessageOverridesOptions, 'read'>
) {
	const applied: Array<MessageOverrideDelivery['overrides'] | null> = [];
	const languages: Array<readonly AddedLanguage[]> = [];
	const source = await loadMessageOverrides({
		fingerprint: FP,
		storage: null,
		copyKey: KEY,
		apply: (overrides, list) => {
			applied.push(overrides);
			languages.push(list);
		},
		...options
	});
	return { source, applied, languages };
}
const answers = (value: unknown) => () => Promise.resolve(value);
const fails = () => Promise.reject(new Error('offline'));

describe('loadMessageOverrides: a read that succeeded', () => {
	it('uses the delivered overrides and stores them', async () => {
		const storage = memoryStorage();
		const { source, applied } = await load({
			read: answers({ fingerprint: FP, overrides: SAVE }),
			storage
		});
		expect(source).toBe('server');
		expect(applied).toEqual([SAVE]);
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: SAVE, languages: [] });
	});

	it('ADR: an empty delivery replaces the copy, so a later failed read shows the standard texts', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const first = await load({
			read: answers({ fingerprint: FP, overrides: {} }),
			storage
		});
		expect(first.source).toBe('server');
		expect(first.applied).toEqual([{}]);
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: {}, languages: [] });
		const second = await load({ read: fails, storage });
		expect(second.applied).toEqual([{}]);
	});

	it('with another fingerprint: standard texts, and the copy is replaced (not used by this build)', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const first = await load({
			read: answers({ fingerprint: OTHER_FP, overrides: { ja: { 'common.save': '別の版' } } }),
			storage
		});
		expect(first.source).toBe('standard');
		expect(first.applied).toEqual([null]);
		expect(copyOf(storage)?.fingerprint).toBe(OTHER_FP);
		// The older copy of this build does not come back when the next read fails.
		const second = await load({ read: fails, storage });
		expect(second.source).toBe('standard');
		expect(second.applied).toEqual([null]);
	});

	it('removes the old copy when the new one cannot be written', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		storage.setItem = () => {
			throw new DOMException('full', 'QuotaExceededError');
		};
		const { source, applied } = await load({
			read: answers({ fingerprint: FP, overrides: {} }),
			storage
		});
		expect(source).toBe('server');
		expect(applied).toEqual([{}]);
		expect(storage.data.size).toBe(0);
	});
});

describe('loadMessageOverrides: a read that failed', () => {
	it("uses the copy when its fingerprint is this build's", async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const { source, applied } = await load({ read: fails, storage });
		expect(source).toBe('copy');
		expect(applied).toEqual([SAVE]);
		expect(copyOf(storage)?.overrides).toEqual(SAVE);
	});

	it('ADR: does not use a copy written for other keys/placeholders', async () => {
		const storage = stored({ fingerprint: OTHER_FP, overrides: SAVE });
		const { source, applied } = await load({ read: fails, storage });
		expect(source).toBe('standard');
		expect(applied).toEqual([null]);
	});

	it.each([
		['a 404 body', { kind: 'not_found' }],
		['null', null],
		['overrides of the wrong shape', { fingerprint: FP, overrides: { ja: { a: 1 } } }],
		['no fingerprint', { overrides: SAVE }]
	])('treats %s as a failed read: the copy is used and kept', async (_name, value) => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const { source, applied } = await load({ read: answers(value), storage });
		expect(source).toBe('copy');
		expect(applied).toEqual([SAVE]);
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: SAVE });
	});

	it('a read that throws synchronously is a failed read too', async () => {
		const { source } = await load({
			read: () => {
				throw new Error('no invoke');
			}
		});
		expect(source).toBe('standard');
	});

	it.each([
		['broken JSON', '{"fingerprint":'],
		['another shape', JSON.stringify({ fingerprint: FP, overrides: { ja: 1 } })],
		['a JSON null', 'null'],
		['the prototype copy (v0)', JSON.stringify({ locale: 'ja', texts: SAVE })]
	])('starts with the standard texts when the copy is %s', async (_name, raw) => {
		const storage = memoryStorage({ [`${KEY}#x`]: raw });
		const { source, applied } = await load({ read: fails, storage });
		expect(source).toBe('standard');
		expect(applied).toEqual([null]);
	});

	it('starts without storage, and with storage that throws on every call', async () => {
		expect((await load({ read: fails, storage: null })).source).toBe('standard');
		const broken = {
			getItem: () => {
				throw new DOMException('denied', 'SecurityError');
			},
			setItem: () => {
				throw new DOMException('denied', 'SecurityError');
			},
			removeItem: () => {
				throw new DOMException('denied', 'SecurityError');
			},
			key: () => {
				throw new DOMException('denied', 'SecurityError');
			},
			length: 1
		};
		expect((await load({ read: fails, storage: broken })).source).toBe('standard');
		const fresh = await load({
			read: answers({ fingerprint: FP, overrides: SAVE }),
			storage: broken
		});
		expect(fresh.source).toBe('server');
		expect(fresh.applied).toEqual([SAVE]);
	});

	it('falls back to the standard texts when applying throws', async () => {
		const source = await loadMessageOverrides({
			fingerprint: FP,
			read: answers({ fingerprint: FP, overrides: SAVE }),
			storage: null,
			copyKey: KEY,
			apply: () => {
				throw new Error('boom');
			}
		});
		expect(source).toBe('standard');
	});
});

describe('loadMessageOverrides: the time limit', () => {
	beforeEach(() => void vi.useFakeTimers());
	afterEach(() => void vi.useRealTimers());

	it('is about 2 seconds', () => {
		expect(MESSAGE_OVERRIDES_TIMEOUT_MS).toBe(2000);
	});

	it('gives up at the limit, aborts the read and uses the copy', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		let signal: AbortSignal | undefined;
		const pending = load({
			read: (s) => {
				signal = s;
				return new Promise(() => {});
			},
			storage
		});
		let done = false;
		void pending.then(() => (done = true));
		await vi.advanceTimersByTimeAsync(MESSAGE_OVERRIDES_TIMEOUT_MS - 1);
		expect(done).toBe(false);
		expect(signal?.aborted).toBe(false);
		await vi.advanceTimersByTimeAsync(1);
		const { source, applied } = await pending;
		expect(source).toBe('copy');
		expect(applied).toEqual([SAVE]);
		expect(signal?.aborted).toBe(true);
	});

	it('does not wait for the limit when the read answers or fails first', async () => {
		const fresh = load({ read: answers({ fingerprint: FP, overrides: SAVE }) });
		await vi.advanceTimersByTimeAsync(0);
		expect((await fresh).source).toBe('server');
		expect(vi.getTimerCount()).toBe(0);
	});

	it('an answer after the limit is not used on this page but replaces the copy', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		let answer: (value: unknown) => void = () => {};
		const pending = load({
			read: () => new Promise((resolve) => (answer = resolve)),
			storage
		});
		await vi.advanceTimersByTimeAsync(MESSAGE_OVERRIDES_TIMEOUT_MS);
		const { source, applied } = await pending;
		expect(source).toBe('copy');
		expect(applied).toEqual([SAVE]);
		answer({ fingerprint: FP, overrides: {} });
		await vi.advanceTimersByTimeAsync(0);
		expect(applied).toEqual([SAVE]); // this page keeps what it started with
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: {}, languages: [] });
	});

	/** Starts a read that is answered by hand, after the page gave up waiting. */
	async function lateRead(storage: ReturnType<typeof memoryStorage>) {
		let answer: (value: unknown) => void = () => {};
		const slow = load({ read: () => new Promise((resolve) => (answer = resolve)), storage });
		await vi.advanceTimersByTimeAsync(MESSAGE_OVERRIDES_TIMEOUT_MS);
		await slow;
		return async (value: unknown) => {
			answer(value);
			await vi.advanceTimersByTimeAsync(0);
		};
	}

	it.each([
		['with the clock running', 0],
		['with the clock unchanged', -MESSAGE_OVERRIDES_TIMEOUT_MS],
		['with the clock set back', -3_600_000]
	])('ADR: a late answer does not bring back texts that were reset, %s', async (_name, shift) => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const answer = await lateRead(storage);
		vi.setSystemTime(Date.now() + shift);
		// Another read starts later and finishes first: the texts were reset meanwhile.
		await load({ read: answers({ fingerprint: FP, overrides: {} }), storage });
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: {}, languages: [] });
		await answer({ fingerprint: FP, overrides: SAVE });
		const offline = await load({ read: fails, storage });
		expect(offline.applied).not.toContainEqual(SAVE);
		expect(offline.source).toBe('standard');
	});

	it('ADR: nor when both tabs write at the same moment', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const older = await lateRead(storage);
		const newer = await lateRead(storage);
		// The empty answer lands in the middle of the older one's write.
		const setItem = storage.setItem;
		let inner: Promise<void> | undefined;
		storage.setItem = (key, value) => {
			storage.setItem = setItem;
			inner = newer({ fingerprint: FP, overrides: {} });
			setItem(key, value);
		};
		await older({ fingerprint: FP, overrides: SAVE });
		await inner;
		expect(copiesOf(storage)).toHaveLength(2);
		expect((await load({ read: fails, storage })).source).toBe('standard');
	});

	it('copies that differ are replaced by the next read that succeeds', async () => {
		const storage = memoryStorage();
		const first = await lateRead(storage);
		const second = await lateRead(storage);
		await load({ read: answers({ fingerprint: FP, overrides: {} }), storage });
		await second({ fingerprint: FP, overrides: SAVE });
		await first({ fingerprint: FP, overrides: SAVE });
		expect((await load({ read: fails, storage })).source).toBe('standard');
		await load({ read: answers({ fingerprint: FP, overrides: SAVE }), storage });
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: SAVE, languages: [] });
	});

	it('a copy that cannot be written in full still keeps an older answer from being used', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const answer = await lateRead(storage);
		const setItem = storage.setItem;
		storage.setItem = (key, value) => {
			if (value.length > 10) throw new DOMException('full', 'QuotaExceededError');
			setItem(key, value);
		};
		await load({ read: answers({ fingerprint: FP, overrides: {} }), storage });
		storage.setItem = setItem;
		await answer({ fingerprint: FP, overrides: SAVE });
		expect((await load({ read: fails, storage })).source).toBe('standard');
	});

	it.each([
		['the whole copy', 1_000],
		['only the marker', 10]
	])(
		'ADR: storage that is completely full until the old copy goes, then takes %s',
		async (_name, room) => {
			const storage = stored({ fingerprint: FP, overrides: SAVE });
			const answer = await lateRead(storage);
			const setItem = storage.setItem;
			storage.setItem = (key, value) => {
				if (storage.data.has(`${KEY}#earlier`) || value.length > room) {
					throw new DOMException('full', 'QuotaExceededError');
				}
				setItem(key, value);
			};
			await load({ read: answers({ fingerprint: FP, overrides: {} }), storage });
			expect(storage.data.size).toBe(1);
			storage.setItem = setItem;
			await answer({ fingerprint: FP, overrides: SAVE });
			expect((await load({ read: fails, storage })).source).toBe('standard');
		}
	);

	it('two reads with the same answer keep the copy', async () => {
		const storage = memoryStorage();
		const answer = await lateRead(storage);
		await load({ read: answers({ fingerprint: FP, overrides: SAVE }), storage });
		await answer({ fingerprint: FP, overrides: SAVE });
		const offline = await load({ read: fails, storage });
		expect(offline.source).toBe('copy');
		expect(offline.applied).toEqual([SAVE]);
	});
});

describe('loadMessageOverrides: a build without the hook', () => {
	it('reads nothing and applies nothing', async () => {
		const read = vi.fn(fails);
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const { source, applied } = await load({ fingerprint: null, read, storage });
		expect(source).toBe('off');
		expect(read).not.toHaveBeenCalled();
		expect(applied).toEqual([]);
	});
});

describe('loadMessageOverrides: the languages an administrator added', () => {
	const FR = { code: 'fr', name: 'Français', fallbackLocale: 'en' };
	const TEXTS = { fr: { 'common.save': 'Enregistrer' } };

	it('hands the delivered list over with the texts and stores it with the copy', async () => {
		const storage = memoryStorage();
		const online = await load({
			read: answers({ fingerprint: FP, overrides: TEXTS, languages: [FR] }),
			storage
		});
		expect(online.languages).toEqual([[FR]]);
		expect(copyOf(storage)).toEqual({ fingerprint: FP, overrides: TEXTS, languages: [FR] });
		const offline = await load({ read: fails, storage });
		expect(offline.source).toBe('copy');
		expect(offline.languages).toEqual([[FR]]);
	});

	it('an answer without the field (a server that does not use the feature) means none', async () => {
		const { languages } = await load({ read: answers({ fingerprint: FP, overrides: SAVE }) });
		expect(languages).toEqual([[]]);
	});

	it('reads a copy stored before the field existed', async () => {
		const storage = stored({ fingerprint: FP, overrides: SAVE });
		const { source, applied, languages } = await load({ read: fails, storage });
		expect(source).toBe('copy');
		expect(applied).toEqual([SAVE]);
		expect(languages).toEqual([[]]);
	});

	it('there are none with another fingerprint, from the server or from the copy', async () => {
		const other = { fingerprint: OTHER_FP, overrides: TEXTS, languages: [FR] };
		const storage = memoryStorage();
		const online = await load({ read: answers(other), storage });
		expect(online.languages).toEqual([[]]);
		const offline = await load({ read: fails, storage });
		expect(offline.source).toBe('standard');
		expect(offline.languages).toEqual([[]]);
	});

	it('a malformed list is a failed read: the copy is used and stays', async () => {
		const storage = stored({ fingerprint: FP, overrides: TEXTS, languages: [FR] });
		const { source, languages } = await load({
			read: answers({ fingerprint: FP, overrides: {}, languages: [{ code: 'de' }] }),
			storage
		});
		expect(source).toBe('copy');
		expect(languages).toEqual([[FR]]);
		expect(copyOf(storage).languages).toEqual([FR]);
	});

	it('copies that differ only in the list are not used', async () => {
		const storage = memoryStorage({
			[`${KEY}#a`]: JSON.stringify({ fingerprint: FP, overrides: TEXTS, languages: [FR] }),
			[`${KEY}#b`]: JSON.stringify({ fingerprint: FP, overrides: TEXTS, languages: [] })
		});
		const { source, applied, languages } = await load({ read: fails, storage });
		expect(source).toBe('standard');
		expect(applied).toEqual([null]);
		expect(languages).toEqual([[]]);
	});
});

describe('standardMessagesRequested', () => {
	it('is off without the parameter and without an earlier choice', () => {
		const session = memoryStorage();
		expect(standardMessagesRequested('', session)).toBe(false);
		expect(standardMessagesRequested('?q=1&banto-messages=other', session)).toBe(false);
		expect(session.data.size).toBe(0);
	});

	it('`standard` turns it on for the tab, later pages keep it, `custom` turns it off', () => {
		const session = memoryStorage();
		expect(standardMessagesRequested('?banto-messages=standard', session)).toBe(true);
		expect(session.data.get(STANDARD_MESSAGES_KEY)).toBe('1');
		expect(standardMessagesRequested('', session)).toBe(true);
		expect(standardMessagesRequested('?page=2', session)).toBe(true);
		expect(standardMessagesRequested('?banto-messages=custom', session)).toBe(false);
		expect(standardMessagesRequested('', session)).toBe(false);
	});

	it('works for the page it is on when sessionStorage is missing or throws', () => {
		expect(standardMessagesRequested('?banto-messages=standard', null)).toBe(true);
		expect(standardMessagesRequested('', null)).toBe(false);
		const broken = {
			getItem: () => {
				throw new Error('denied');
			},
			setItem: () => {
				throw new Error('denied');
			},
			removeItem: () => {
				throw new Error('denied');
			}
		};
		expect(standardMessagesRequested('?banto-messages=standard', broken)).toBe(true);
		expect(standardMessagesRequested('?banto-messages=custom', broken)).toBe(false);
		expect(standardMessagesRequested('', broken)).toBe(false);
	});
});

describe('messagesChoiceRequested: one choice per tab (the standard texts, a trial, or neither)', () => {
	it('`try:<code>` is remembered under the same key, in place of the standard texts - and the other way round', () => {
		const session = memoryStorage();
		expect(messagesChoiceRequested('', session)).toBe('custom');
		expect(messagesChoiceRequested('?banto-messages=standard', session)).toBe('standard');
		expect(messagesChoiceRequested('?banto-messages=try:fr', session)).toBe('try:fr');
		expect([...session.data]).toEqual([[STANDARD_MESSAGES_KEY, 'try:fr']]);
		expect(standardMessagesRequested('', session)).toBe(false);
		expect(messagesChoiceRequested('?page=2', session)).toBe('try:fr');
		expect(messagesChoiceRequested('?banto-messages=try%3Apt-BR', session)).toBe('try:pt-BR');
		expect(messagesChoiceRequested('?banto-messages=standard', session)).toBe('standard');
		expect([...session.data]).toEqual([[STANDARD_MESSAGES_KEY, '1']]);
		expect(messagesChoiceRequested('', session)).toBe('standard');
		expect(messagesChoiceRequested('?banto-messages=try:fr', session)).toBe('try:fr');
		expect(messagesChoiceRequested('?banto-messages=custom', session)).toBe('custom');
		expect(session.data.size).toBe(0);
	});

	it.each(['try:', 'try:en', 'try:FR', 'try:fr_FR', 'try:fr;x', 'try', 'TRY:fr', 'other'])(
		'a value that is not a choice (%j) is ignored: the earlier choice holds',
		(value) => {
			const query = `?banto-messages=${encodeURIComponent(value)}`;
			const session = memoryStorage();
			expect(messagesChoiceRequested(query, session)).toBe('custom');
			expect(session.data.size).toBe(0);
			session.setItem(STANDARD_MESSAGES_KEY, 'try:de');
			expect(messagesChoiceRequested(query, session)).toBe('try:de');
			session.setItem(STANDARD_MESSAGES_KEY, '1');
			expect(messagesChoiceRequested(query, session)).toBe('standard');
			expect(urlWithoutMessagesChoice(`http://h/${query}`, session)).toBeNull();
		}
	);

	it('a remembered value that is not a choice counts as none', () => {
		for (const stored of ['try:en', 'try:x y', '0', 'standard']) {
			const session = memoryStorage({ [STANDARD_MESSAGES_KEY]: stored });
			expect(messagesChoiceRequested('', session)).toBe('custom');
		}
	});

	it('without usable sessionStorage a trial holds for the page it is asked on', () => {
		expect(messagesChoiceRequested('?banto-messages=try:fr', null)).toBe('try:fr');
		expect(messagesChoiceRequested('', null)).toBe('custom');
	});

	it('the URL loses the trial once the tab remembers it', () => {
		const session = memoryStorage();
		const href = 'http://h/items?q=1&banto-messages=try%3Afr#x';
		expect(urlWithoutMessagesChoice(href, session)).toBeNull();
		messagesChoiceRequested('?q=1&banto-messages=try%3Afr', session);
		expect(urlWithoutMessagesChoice(href, session)?.href).toBe('http://h/items?q=1#x');
		// Another trial than the remembered one stays in.
		expect(urlWithoutMessagesChoice('http://h/?banto-messages=try:de', session)).toBeNull();
		expect(urlWithoutMessagesChoice('http://h/?banto-messages=standard', session)).toBeNull();
	});
});

describe('urlWithoutMessagesChoice', () => {
	const without = (href: string, session: ReturnType<typeof memoryStorage> | null) =>
		urlWithoutMessagesChoice(href, session)?.href ?? null;

	it('takes out only the choice, once the tab remembers it', () => {
		const session = memoryStorage();
		session.setItem(STANDARD_MESSAGES_KEY, '1');
		expect(without('http://h/items?q=1&banto-messages=standard&p=2#x', session)).toBe(
			'http://h/items?q=1&p=2#x'
		);
		expect(without('http://h/?banto-messages=custom', memoryStorage())).toBe('http://h/');
	});

	it('leaves the URL alone without a choice, or when the tab could not remember it', () => {
		expect(without('http://h/items?q=1', memoryStorage())).toBeNull();
		expect(without('http://h/?banto-messages=other', memoryStorage())).toBeNull();
		expect(without('http://h/?banto-messages=standard', null)).toBeNull();
		expect(without('http://h/?banto-messages=standard', memoryStorage())).toBeNull();
	});
});

describe('urlWithoutTrialChoice (a trial that ended; PR #1289 review)', () => {
	it('takes a trial out, whatever the tab remembers, and keeps the other parameters and the hash', () => {
		expect(
			urlWithoutTrialChoice('http://localhost/items?id=3&banto-messages=try:fr&q=a%20b#row')?.href
		).toBe('http://localhost/items?id=3&q=a+b#row');
		expect(urlWithoutTrialChoice('http://localhost/items?banto-messages=try:pt-BR')?.href).toBe(
			'http://localhost/items'
		);
	});

	it.each([
		'http://localhost/items?banto-messages=standard',
		'http://localhost/items?banto-messages=custom',
		'http://localhost/items?banto-messages=try:en',
		'http://localhost/items?banto-messages=try:',
		'http://localhost/items?id=3#row',
		'not a url'
	])('leaves %s alone', (href) => {
		expect(urlWithoutTrialChoice(href)).toBeNull();
	});
});

describe('messageOverridesCopyKey', () => {
	it('separates the way of running and the base path', () => {
		const keys = [
			messageOverridesCopyKey('server', '/'),
			messageOverridesCopyKey('tauri', '/'),
			messageOverridesCopyKey('server', '/banto/'),
			messageOverridesCopyKey('server', '/other/')
		];
		expect(new Set(keys).size).toBe(4);
		expect(messageOverridesCopyKey('server', '')).toBe(messageOverridesCopyKey('server', '/'));
		expect(keys[0]).toBe('banto.messageOverrides.server:/');
	});
});

describe('startMessageOverrides (the app wiring)', () => {
	beforeEach(() => {
		vi.resetModules();
		signedIn.who = ADMIN;
		trialReload.reloadWhenSettled.mockReset();
		tauri.invoke.mockReset();
	});
	afterEach(() => void vi.unstubAllGlobals());

	/** A page of a build that has the hook: the plugin's constant, storage and a location. */
	async function page(search = '') {
		const local = memoryStorage();
		const session = memoryStorage();
		vi.stubGlobal('__BANTO_MESSAGE_FINGERPRINT__', FP);
		vi.stubGlobal('localStorage', local);
		vi.stubGlobal('sessionStorage', session);
		vi.stubGlobal('location', { search, origin: 'http://localhost' });
		const runtime = await import('./messageOverrides');
		const loader = await import('./messageOverridesLoader');
		return { local, session, runtime, loader };
	}
	const json = (status: number, body: unknown) =>
		new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

	it('server: reads the public route with the client header and applies the texts', async () => {
		const fetchMock = vi.fn(async () => json(200, { fingerprint: FP, overrides: SAVE }));
		vi.stubGlobal('fetch', fetchMock);
		const { local, runtime, loader } = await page();
		await loader.startMessageOverrides('server');
		expect(fetchMock).toHaveBeenCalledTimes(1);
		const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/message-overrides');
		expect(init.headers).toEqual({ 'X-Banto-Client': 'banto' });
		expect(init.signal).toBeInstanceOf(AbortSignal);
		expect(runtime.overrideMessage('common.save', 'ja')).toBe('保管');
		expect([...local.data.keys()]).toEqual([
			expect.stringMatching(/^banto\.messageOverrides\.server:\/#/)
		]);
	});

	it.each([
		['an older server without the route (404)', async () => json(404, { kind: 'not_found' })],
		['a server error', async () => json(500, { kind: 'storage' })],
		['no connection', async () => Promise.reject(new TypeError('Failed to fetch'))],
		['an answer that is not JSON', async () => new Response('<html>', { status: 200 })]
	])('server: starts with the standard texts on %s', async (_name, reply) => {
		vi.stubGlobal('fetch', vi.fn(reply));
		const { local, runtime, loader } = await page();
		await expect(loader.startMessageOverrides('server')).resolves.toBeUndefined();
		expect(runtime.hasMessageOverrides()).toBe(false);
		expect(local.data.size).toBe(0);
	});

	it('tauri: reads through the command, under its own copy key, never through fetch', async () => {
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		tauri.invoke.mockResolvedValue({ fingerprint: FP, overrides: SAVE });
		const { local, runtime, loader } = await page();
		await loader.startMessageOverrides('tauri');
		expect(tauri.invoke).toHaveBeenCalledWith('message_overrides_get');
		expect(fetchMock).not.toHaveBeenCalled();
		expect(runtime.overrideMessage('common.save', 'ja')).toBe('保管');
		expect([...local.data.keys()]).toEqual([
			expect.stringMatching(/^banto\.messageOverrides\.tauri:\/#/)
		]);
	});

	it('tauri: a failing command does not stop the start', async () => {
		tauri.invoke.mockRejectedValue({ kind: 'storage', message: 'x' });
		const { runtime, loader } = await page();
		await expect(loader.startMessageOverrides('tauri')).resolves.toBeUndefined();
		expect(runtime.hasMessageOverrides()).toBe(false);
	});

	it('`?banto-messages=standard`: no read, no copy, and the tab remembers', async () => {
		const fetchMock = vi.fn(async () => json(200, { fingerprint: FP, overrides: SAVE }));
		vi.stubGlobal('fetch', fetchMock);
		const { local, session, runtime, loader } = await page('?banto-messages=standard');
		local.setItem(
			'banto.messageOverrides.server:/#x',
			JSON.stringify({ fingerprint: FP, overrides: SAVE })
		);
		await loader.startMessageOverrides('server');
		expect(fetchMock).not.toHaveBeenCalled();
		expect(runtime.hasMessageOverrides()).toBe(false);
		expect(session.data.get(STANDARD_MESSAGES_KEY)).toBe('1');
	});

	it.each(['standard', 'custom'] as const)(
		'reopening with the %s texts only changes the URL: nothing is remembered until the page loads',
		async (choice) => {
			const { session, loader } = await page();
			const replace = vi.fn();
			vi.stubGlobal('location', {
				href: 'http://localhost/items?q=a&banto-messages=old#x',
				replace
			});
			loader.reopenWithMessages(choice);
			expect(String(replace.mock.calls[0]?.[0])).toBe(
				`http://localhost/items?q=a&banto-messages=${choice}#x`
			);
			expect(session.data.size).toBe(0);
		}
	);

	it.each([
		['standard', 0],
		['custom', 1]
	])('`%s` counts even when a redirect drops it before the start', async (choice, reads) => {
		const fetchMock = vi.fn(async () => json(200, { fingerprint: FP, overrides: SAVE }));
		vi.stubGlobal('fetch', fetchMock);
		const { session, loader } = await page(`?banto-messages=${choice}`);
		vi.stubGlobal('location', { search: '', origin: 'http://localhost' });
		await loader.startMessageOverrides('server');
		expect(fetchMock).toHaveBeenCalledTimes(reads);
		expect(session.data.has(STANDARD_MESSAGES_KEY)).toBe(choice === 'standard');
	});

	it('server: the chosen added language is shown once its list arrived, and its fallback is remembered', async () => {
		const delivery = {
			fingerprint: FP,
			overrides: { fr: { 'common.save': 'Enregistrer' }, en: { 'common.cancel': 'Abort' } },
			languages: [{ code: 'fr', name: 'Français', fallbackLocale: 'en' }]
		};
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json(200, delivery))
		);
		const { local, runtime, loader } = await page();
		local.setItem('banto.locale', 'fr');
		const language = await import('./displayLanguage');
		// Before the list: the fallback is unknown, so the default locale.
		expect(language.paraglideLocale()).toBe('ja');
		await loader.startMessageOverrides('server');
		expect(language.paraglideLocale()).toBe('en');
		expect(language.shownLanguage()).toBe('fr');
		expect(runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
		expect(runtime.overrideMessage('common.cancel', 'en')).toBe('Abort');
		expect(local.getItem('banto.locale.fallback')).toBe('en');
		expect(local.getItem('banto.locale')).toBe('fr');
	});

	it('`?banto-messages=standard`: no added language either', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => json(200, {}))
		);
		const { local, runtime, loader } = await page('?banto-messages=standard');
		local.setItem('banto.locale', 'fr');
		local.setItem('banto.locale.fallback', 'en');
		const language = await import('./displayLanguage');
		await loader.startMessageOverrides('server');
		expect(language.shownLanguage()).toBe('en');
		expect(language.addedLanguageChoices()).toEqual([]);
		expect(runtime.hasMessageOverrides()).toBe(false);
		expect(local.getItem('banto.locale')).toBe('fr');
	});

	it('a build without the hook reads nothing', async () => {
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		const { loader } = await page();
		vi.stubGlobal('__BANTO_MESSAGE_FINGERPRINT__', undefined);
		vi.resetModules();
		const plain = await import('./messageOverridesLoader');
		await plain.startMessageOverrides('server');
		await loader.startMessageOverrides('server');
		expect(fetchMock).toHaveBeenCalledTimes(1); // only the build that has the hook
	});

	describe('`?banto-messages=try:<code>`: an added language tried out on this tab', () => {
		const PUBLIC = {
			fingerprint: FP,
			overrides: { en: { 'common.cancel': 'Abort' }, de: { 'common.save': 'Speichern' } },
			languages: [{ code: 'de', name: 'Deutsch', fallbackLocale: 'ja' }]
		};
		const LANGUAGES = {
			languages: [
				{ code: 'de', name: 'Deutsch', fallbackLocale: 'ja', published: true },
				{ code: 'fr', name: 'Français', fallbackLocale: 'en', published: false }
			]
		};
		const ROWS = {
			fingerprint: FP,
			rows: [
				{ locale: 'fr', key: 'common.save', text: 'Enregistrer', status: 'active' },
				{ locale: 'fr', key: 'common.gone', text: 'Parti', status: 'missingKey' }
			]
		};
		/** The server: the public route, and the two administrator routes answering `admin`. */
		function server(admin: (url: string) => Response | Promise<Response>) {
			const fetchMock = vi.fn(async (url: string) =>
				url === '/api/message-overrides' ? json(200, PUBLIC) : admin(url)
			);
			vi.stubGlobal('fetch', fetchMock);
			return fetchMock;
		}
		const allowed = (url: string) => json(200, url.endsWith('/languages') ? LANGUAGES : ROWS);

		it('shows it, and stores nothing of it: the copy is the public answer, the choice stays in the tab', async () => {
			const fetchMock = server(allowed);
			const { local, session, runtime, loader } = await page('?banto-messages=try:fr');
			local.setItem('banto.locale', 'ja');
			const language = await import('./displayLanguage');
			const trial = await import('./messageTrial');
			await loader.startMessageOverrides('server');
			expect(fetchMock.mock.calls.map(([url]) => url).sort()).toEqual([
				'/api/message-overrides',
				'/api/message-overrides/languages',
				'/api/message-overrides/rows'
			]);
			expect(trial.messageTrial()).toEqual({ status: 'on', code: 'fr', name: 'Français' });
			expect(runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
			expect(runtime.overrideMessage('common.cancel', 'en')).toBe('Abort');
			expect(runtime.overrideMessage('common.gone', 'en')).toBeUndefined();
			expect(language.shownLanguage()).toBe('fr');
			expect(language.addedLanguageChoices()).toEqual([{ code: 'de', name: 'Deutsch' }]);
			expect(loader.standardMessagesTab()).toBe(false);

			expect(session.data.get(STANDARD_MESSAGES_KEY)).toBe('try:fr');
			const stored = [...local.data].filter(([key]) => key !== 'banto.locale');
			expect(local.getItem('banto.locale')).toBe('ja');
			expect(stored).toHaveLength(1);
			expect(stored[0][0]).toMatch(/^banto\.messageOverrides\.server:\/#/);
			expect(JSON.parse(stored[0][1])).toEqual(PUBLIC);
			expect(JSON.stringify([...local.data])).not.toContain('Enregistrer');
		});

		it('tauri: reads through the administrator commands', async () => {
			tauri.invoke.mockImplementation(async (command: string) => {
				if (command === 'message_overrides_get') return PUBLIC;
				return command === 'message_languages_list' ? LANGUAGES : ROWS;
			});
			const { runtime, loader } = await page('?banto-messages=try:fr');
			await loader.startMessageOverrides('tauri');
			expect(tauri.invoke.mock.calls.map(([command]) => command).sort()).toEqual([
				'message_languages_list',
				'message_overrides_get',
				'message_overrides_list'
			]);
			expect(runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
		});

		it.each([401, 403])(
			'%i: the trial is over, the tab forgets it, the page opens as usual',
			async (status) => {
				server(() => json(status, { kind: 'forbidden' }));
				const { session, runtime, loader } = await page('?banto-messages=try:fr');
				const language = await import('./displayLanguage');
				const trial = await import('./messageTrial');
				await loader.startMessageOverrides('server');
				expect(trial.messageTrial()).toEqual({ status: 'off' });
				expect(session.data.size).toBe(0);
				expect(runtime.overrideMessage('common.save', 'en')).toBeUndefined();
				expect(runtime.overrideMessage('common.cancel', 'en')).toBe('Abort');
				expect(language.shownLanguage()).toBe('ja');
			}
		);

		it('nobody is signed in: the administrator routes are not even asked', async () => {
			const fetchMock = server(allowed);
			signedIn.who = null;
			const { session, runtime, loader } = await page('?banto-messages=try:fr');
			const trial = await import('./messageTrial');
			await loader.startMessageOverrides('server');
			expect(fetchMock.mock.calls.map(([url]) => url)).toEqual(['/api/message-overrides']);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
			expect(session.data.size).toBe(0);
			expect(runtime.overrideMessage('common.save', 'en')).toBeUndefined();
		});

		it('no connection for the trial: as usual, and the tab still remembers it', async () => {
			server(() => Promise.reject(new TypeError('Failed to fetch')));
			const { session, runtime, loader } = await page('?banto-messages=try:fr');
			const trial = await import('./messageTrial');
			await loader.startMessageOverrides('server');
			expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(session.data.get(STANDARD_MESSAGES_KEY)).toBe('try:fr');
			expect(runtime.overrideMessage('common.cancel', 'en')).toBe('Abort');
		});

		it('ending it with the session makes the tab forget it, and leaves another choice alone', async () => {
			server(allowed);
			const { session, runtime, loader } = await page('?banto-messages=try:fr');
			const trial = await import('./messageTrial');
			await loader.startMessageOverrides('server');
			expect(trial.messageTrial().status).toBe('on');
			signedIn.who = null;
			await signedIn.controller?.resolve();
			expect(trial.messageTrial()).toEqual({ status: 'leaving' });
			expect(trialReload.reloadWhenSettled).toHaveBeenCalledTimes(1);
			expect(session.data.size).toBe(0);
			expect(runtime.overrideMessage('common.save', 'en')).toBeUndefined();
			expect(runtime.overrideMessage('common.cancel', 'en')).toBe('Abort');
		});

		describe('without usable sessionStorage the URL is the only memory (PR #1289 review)', () => {
			/** Such a page: the parameter stays in the URL while the trial lasts. */
			async function pageWithoutSession(href: string) {
				const replaceState = vi.fn();
				const place = { href, search: new URL(href).search, origin: 'http://localhost' };
				vi.stubGlobal('__BANTO_MESSAGE_FINGERPRINT__', FP);
				vi.stubGlobal('localStorage', memoryStorage());
				vi.stubGlobal('sessionStorage', undefined);
				vi.stubGlobal('location', place);
				vi.stubGlobal('history', { state: { page: 1 }, replaceState });
				const loader = await import('./messageOverridesLoader');
				const trial = await import('./messageTrial');
				return { loader, trial, replaceState, place };
			}
			const HREF = 'http://localhost/items?id=3&banto-messages=try:fr#row';

			it('a trial that ends with its session leaves the URL too: a reload does not start it again', async () => {
				server(allowed);
				const { loader, trial, replaceState } = await pageWithoutSession(HREF);
				await loader.startMessageOverrides('server');
				expect(trial.messageTrial().status).toBe('on');
				// While it lasts the parameter is what a reload finds.
				expect(replaceState).not.toHaveBeenCalled();
				signedIn.who = null;
				await signedIn.controller?.resolve();
				expect(trial.messageTrial()).toEqual({ status: 'leaving' });
				expect(replaceState).toHaveBeenCalledTimes(1);
				const [state, unused, url] = replaceState.mock.calls[0] as [unknown, string, URL];
				expect(state).toEqual({ page: 1 });
				expect(unused).toBe('');
				expect(url.href).toBe('http://localhost/items?id=3#row');
				// The reload: that URL asks for nothing.
				expect(messagesChoiceRequested(url.search, null)).toBe('custom');
			});

			it.each([401, 403])('%i: a trial that is refused leaves the URL as well', async (status) => {
				server(() => json(status, {}));
				const { loader, trial, replaceState } = await pageWithoutSession(HREF);
				await loader.startMessageOverrides('server');
				expect(trial.messageTrial()).toEqual({ status: 'off' });
				expect(replaceState).toHaveBeenCalledTimes(1);
				expect((replaceState.mock.calls[0][2] as URL).href).toBe('http://localhost/items?id=3#row');
			});

			it('another choice the URL holds by then is not taken out', async () => {
				server(allowed);
				const { loader, trial, replaceState, place } = await pageWithoutSession(HREF);
				await loader.startMessageOverrides('server');
				place.href = 'http://localhost/items?banto-messages=standard';
				expect(trial.endMessageTrial()).toBe(true);
				expect(replaceState).not.toHaveBeenCalled();
			});

			it('a URL that cannot be rewritten does not keep the trial from ending', async () => {
				server(allowed);
				const { loader, trial, replaceState } = await pageWithoutSession(HREF);
				replaceState.mockImplementation(() => {
					throw new Error('SecurityError');
				});
				await loader.startMessageOverrides('server');
				expect(trial.endMessageTrial()).toBe(true);
				expect(replaceState).toHaveBeenCalledTimes(1);
				expect(trial.messageTrial()).toEqual({ status: 'off' });
			});

			it('a tab that tries nothing out never touches the URL', async () => {
				const fetchMock = vi.fn(async () => json(200, PUBLIC));
				vi.stubGlobal('fetch', fetchMock);
				const { loader, replaceState } = await pageWithoutSession(
					'http://localhost/items?banto-messages=standard'
				);
				await loader.startMessageOverrides('server');
				expect(replaceState).not.toHaveBeenCalled();
			});
		});

		it("a page brought back by the Back button reloads only when the tab's choice is another", async () => {
			server(() => json(403, {}));
			const shown: Array<(event: { persisted: boolean }) => void> = [];
			vi.stubGlobal('addEventListener', (type: string, listener: (typeof shown)[number]) => {
				if (type === 'pageshow') shown.push(listener);
			});
			const { session, loader } = await page('?banto-messages=try:fr');
			const reload = vi.fn();
			vi.stubGlobal('location', { search: '', origin: 'http://localhost', reload });
			expect(shown).toHaveLength(1);
			shown[0]({ persisted: true });
			expect(reload).not.toHaveBeenCalled(); // still the trial it was opened with
			session.removeItem(STANDARD_MESSAGES_KEY);
			shown[0]({ persisted: true });
			expect(reload).toHaveBeenCalledTimes(1); // ended on another page of this tab
			session.setItem(STANDARD_MESSAGES_KEY, 'try:fr');
			await loader.startMessageOverrides('server'); // 403: over, and forgotten
			expect(session.data.size).toBe(0);
			shown[0]({ persisted: true });
			expect(reload).toHaveBeenCalledTimes(1);
		});

		it('a build without the hook ignores it: nothing read, nothing remembered', async () => {
			const fetchMock = vi.fn();
			vi.stubGlobal('fetch', fetchMock);
			const session = memoryStorage();
			vi.stubGlobal('sessionStorage', session);
			vi.stubGlobal('localStorage', memoryStorage());
			vi.stubGlobal('location', { search: '?banto-messages=try:fr', origin: 'http://localhost' });
			const plain = await import('./messageOverridesLoader');
			const trial = await import('./messageTrial');
			await plain.startMessageOverrides('server');
			expect(fetchMock).not.toHaveBeenCalled();
			expect(session.data.size).toBe(0);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
		});
	});
});
