/**
 * Trying an added language out on one tab (ADR-0044 "試し表示"): which rows
 * are used, every way the read can end, that nothing is stored, and that it
 * ends with the session. The tab's choice itself (`?banto-messages=try:<code>`)
 * is tested with the loader (`messageOverridesLoader.test.ts`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LoadTrialOptions } from './messageTrial';

const tauri = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
vi.mock('@banto/admin-core', () => ({ getAuthProvider: () => ({ getToken: () => 'token-1' }) }));

const FP = 'a'.repeat(64);
const OTHER_FP = 'b'.repeat(64);
const FR = { code: 'fr', name: 'Français', fallbackLocale: 'en', published: false, revision: 'r' };
const DE = { code: 'de', name: 'Deutsch', fallbackLocale: 'ja', published: true, revision: 'r' };
const row = (locale: string, key: string, text: string, status = 'active') => ({
	locale,
	key,
	text,
	status,
	revision: 'x',
	sourceText: 's',
	standardText: 's'
});
const LANGUAGES = { languages: [DE, FR] };
const ROWS = {
	fingerprint: FP,
	rows: [
		row('de', 'common.save', 'Speichern'),
		row('en', 'common.save', 'Keep'),
		row('fr', 'common.cancel', 'Annuler', 'sourceChanged'),
		row('fr', 'common.gone', 'Parti', 'missingKey'),
		row('fr', 'common.hello', 'Salut {nom}', 'placeholderMismatch'),
		row('fr', 'common.save', 'Enregistrer'),
		row('fr', 'messageOverrides.title', 'Titre', 'excluded')
	],
	textsRevisions: {}
};

let local: Map<string, string>;
let session: Map<string, string>;
const root = { lang: '' };

beforeEach(() => {
	vi.resetModules();
	tauri.invoke.mockReset();
	local = new Map();
	session = new Map();
	root.lang = '';
	const storage = (data: Map<string, string>) => ({
		getItem: (key: string) => data.get(key) ?? null,
		setItem: (key: string, value: string) => void data.set(key, value),
		removeItem: (key: string) => void data.delete(key)
	});
	vi.stubGlobal('localStorage', storage(local));
	vi.stubGlobal('sessionStorage', storage(session));
	vi.stubGlobal('document', { documentElement: root });
});
afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

const load = async () => import('./messageTrial');

describe('the choice', () => {
	it('names an added language by its canonical code, nothing else', async () => {
		const { trialChoice, trialCodeOf } = await load();
		expect(trialChoice('pt-BR')).toBe('try:pt-BR');
		for (const code of ['fr', 'pt-BR', 'zh-Hans', 'zh-Hans-CN', 'es-419']) {
			expect(trialCodeOf(`try:${code}`)).toBe(code);
		}
		for (const choice of [
			null,
			'',
			'standard',
			'custom',
			'1',
			'try:',
			'try:en', // a standard language is not tried out
			'try:ja',
			'try:FR',
			'try:fr_FR',
			'try:fr-fr',
			'try:fr/../x',
			'try:fr&x=1',
			'TRY:fr',
			'fr'
		]) {
			expect(trialCodeOf(choice)).toBeNull();
		}
	});
});

describe('which rows a trial shows (the rules of the public delivery)', () => {
	it('is served = active or sourceChanged, as on the server', async () => {
		const { isServedStatus } = await load();
		expect(
			['active', 'sourceChanged', 'missingKey', 'placeholderMismatch', 'excluded', undefined].map(
				isServedStatus
			)
		).toEqual([true, true, false, false, false, false]);
	});

	it('only the served rows of that one language, published or not', async () => {
		const { selectTrial } = await load();
		expect(selectTrial('fr', FP, LANGUAGES, ROWS)).toEqual({
			kind: 'shown',
			language: { code: 'fr', name: 'Français', fallbackLocale: 'en' },
			texts: { 'common.cancel': 'Annuler', 'common.save': 'Enregistrer' }
		});
		expect(selectTrial('de', FP, LANGUAGES, ROWS)).toMatchObject({
			kind: 'shown',
			texts: { 'common.save': 'Speichern' }
		});
	});

	it('a language without texts is shown too (everything falls back)', async () => {
		const { selectTrial } = await load();
		expect(selectTrial('fr', FP, LANGUAGES, { fingerprint: FP, rows: [] })).toMatchObject({
			kind: 'shown',
			texts: {}
		});
	});

	it('nothing for another build, a language that is not there, or an answer it cannot read', async () => {
		const { selectTrial } = await load();
		expect(selectTrial('fr', FP, LANGUAGES, { ...ROWS, fingerprint: OTHER_FP })).toEqual({
			kind: 'mismatch'
		});
		expect(selectTrial('it', FP, LANGUAGES, ROWS)).toEqual({ kind: 'gone' });
		expect(selectTrial('fr', FP, { languages: [] }, ROWS)).toEqual({ kind: 'gone' });
		for (const [languages, list] of [
			[null, ROWS],
			[{ languages: 'fr' }, ROWS],
			[LANGUAGES, null],
			[LANGUAGES, { fingerprint: FP }],
			[LANGUAGES, { fingerprint: 1, rows: [] }],
			[{ languages: [{ code: 'fr', name: 1, fallbackLocale: 'en' }] }, ROWS],
			[LANGUAGES, { fingerprint: FP, rows: [{ ...row('fr', 'k', 't'), text: 5 }] }]
		]) {
			expect(selectTrial('fr', FP, languages, list)).toEqual({ kind: 'failed' });
		}
	});
});

describe('loadTrial', () => {
	const options = (over: Partial<LoadTrialOptions> = {}): LoadTrialOptions => ({
		code: 'fr',
		fingerprint: FP,
		readLanguages: async () => LANGUAGES,
		readRows: async () => ROWS,
		...over
	});
	const refuse = (reason: unknown) => async () => Promise.reject(reason);

	it('answers what to show', async () => {
		const { loadTrial } = await load();
		expect((await loadTrial(options())).kind).toBe('shown');
	});

	it.each([
		['401', { status: 401 }],
		['403', { status: 403 }],
		['a Tauri command: not signed in', { kind: 'unauthorized', message: 'x' }],
		['a Tauri command: not an administrator', { kind: 'forbidden', message: 'x' }]
	])('not allowed (%s): denied, whichever read says so', async (_name, reason) => {
		const { loadTrial } = await load();
		expect(await loadTrial(options({ readRows: refuse(reason) }))).toEqual({ kind: 'denied' });
		expect(
			await loadTrial(options({ readLanguages: refuse(reason), readRows: refuse({ status: 500 }) }))
		).toEqual({ kind: 'denied' });
	});

	it.each([[{ status: 404 }], [{ kind: 'not_found', message: 'x' }]])(
		'a server without added languages (%j): gone',
		async (reason) => {
			const { loadTrial } = await load();
			expect(await loadTrial(options({ readLanguages: refuse(reason) }))).toEqual({ kind: 'gone' });
		}
	);

	it.each([
		['no connection', new TypeError('Failed to fetch')],
		['a server error', { status: 500 }],
		['a storage error of a command', { kind: 'storage', message: 'x' }],
		['nothing to tell', undefined]
	])('%s: failed', async (_name, reason) => {
		const { loadTrial } = await load();
		expect(await loadTrial(options({ readRows: refuse(reason) }))).toEqual({ kind: 'failed' });
	});

	it('a reader that throws at once is a failed read, not a crash', async () => {
		const { loadTrial } = await load();
		const readRows = () => {
			throw new Error('boom');
		};
		expect(await loadTrial(options({ readRows }))).toEqual({ kind: 'failed' });
	});

	it('gives up at the limit (5 s by default)', async () => {
		vi.useFakeTimers();
		const { loadTrial, MESSAGE_TRIAL_TIMEOUT_MS } = await load();
		expect(MESSAGE_TRIAL_TIMEOUT_MS).toBe(5000);
		let settled: unknown;
		void loadTrial(options({ readRows: () => new Promise(() => {}) })).then((result) => {
			settled = result;
		});
		await vi.advanceTimersByTimeAsync(MESSAGE_TRIAL_TIMEOUT_MS - 1);
		expect(settled).toBeUndefined();
		await vi.advanceTimersByTimeAsync(1);
		expect(settled).toEqual({ kind: 'failed' });
	});
});

describe('startMessageTrial', () => {
	const USUAL = {
		en: { 'common.save': 'Keep', 'common.close': 'Shut' },
		de: { 'common.save': 'x' }
	};

	async function start(
		over: Partial<LoadTrialOptions> = {},
		usual: Promise<typeof USUAL | null> = Promise.resolve(USUAL)
	) {
		const trial = await load();
		const runtime = await import('./messageOverrides');
		const language = await import('./displayLanguage');
		// What the ordinary read did before: its texts, and the published languages.
		runtime.setMessageOverrides(USUAL);
		language.setAddedLanguages([DE]);
		const forget = vi.fn();
		const before = new Map(local);
		await trial.startMessageTrial({
			code: 'fr',
			fingerprint: FP,
			mode: 'server',
			usual,
			forget,
			readLanguages: async () => LANGUAGES,
			readRows: async () => ROWS,
			...over
		});
		return { trial, runtime, language, forget, before };
	}
	/** The trial left nothing in localStorage (the cache of the language, its hint, a copy of the texts). */
	const expectNothingStored = (before: Map<string, string>) => {
		expect([...local]).toEqual([...before]);
		expect(session.size).toBe(0);
	};

	it('shows the language on top of the usual texts, in memory only', async () => {
		local.set('banto.locale', 'ja');
		const { trial, runtime, language, forget, before } = await start();
		expect(trial.messageTrial()).toEqual({ status: 'on', code: 'fr', name: 'Français' });
		// The language's own text, then its fallback's override, then the standard text.
		expect(runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
		expect(runtime.overrideMessage('common.close', 'en')).toBe('Shut');
		expect(runtime.overrideMessage('common.other', 'en')).toBeUndefined();
		// A row that is not served is not shown, and neither is another language's.
		expect(runtime.overrideMessage('common.gone', 'en')).toBeUndefined();
		expect(language.shownLanguage()).toBe('fr');
		expect(language.paraglideLocale()).toBe('en');
		expect(root.lang).toBe('fr');
		// The picker keeps the published languages only, and the stored choice.
		expect(language.addedLanguageChoices()).toEqual([{ code: 'de', name: 'Deutsch' }]);
		expect(language.chosenLanguage()).toBe('ja');
		expect(forget).not.toHaveBeenCalled();
		expectNothingStored(before);
	});

	it('a name that is blank shows as the code', async () => {
		const { trial } = await start({
			readLanguages: async () => ({ languages: [{ ...FR, name: '  ' }] })
		});
		expect(trial.messageTrial()).toMatchObject({ status: 'on', name: 'fr' });
	});

	it('waits for the ordinary read and uses the standard texts when it found none', async () => {
		const { runtime } = await start({}, Promise.resolve(null));
		expect(runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
		expect(runtime.overrideMessage('common.close', 'en')).toBeUndefined();
	});

	it.each([[{ status: 401 }], [{ status: 403 }]])(
		'not allowed (%j): over without a word, the usual texts stay',
		async (reason) => {
			const { trial, runtime, language, forget, before } = await start({
				readRows: async () => Promise.reject(reason)
			});
			expect(trial.messageTrial()).toEqual({ status: 'off' });
			expect(forget).toHaveBeenCalledTimes(1);
			expect(runtime.overrideMessage('common.save', 'en')).toBe('Keep');
			expect(language.trialLanguage()).toBeNull();
			expectNothingStored(before);
		}
	);

	it.each([
		['the language is gone', { readLanguages: async () => ({ languages: [DE] }) }, 'gone'],
		[
			'the texts are for another build',
			{ readRows: async () => ({ ...ROWS, fingerprint: OTHER_FP }) },
			'mismatch'
		]
	] as const)('%s: over, and the reason is kept to be told', async (_name, over, reason) => {
		const { trial, runtime, language, forget, before } = await start(over);
		expect(trial.messageTrial()).toEqual({ status: 'ended', code: 'fr', reason });
		expect(forget).toHaveBeenCalledTimes(1);
		expect(runtime.overrideMessage('common.save', 'en')).toBe('Keep');
		expect(language.trialLanguage()).toBeNull();
		expectNothingStored(before);
	});

	it('no connection: the usual texts, and the tab still remembers the trial', async () => {
		const { trial, runtime, language, forget, before } = await start({
			readRows: async () => Promise.reject(new TypeError('Failed to fetch'))
		});
		expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
		expect(forget).not.toHaveBeenCalled();
		expect(runtime.overrideMessage('common.save', 'en')).toBe('Keep');
		expect(language.trialLanguage()).toBeNull();
		expectNothingStored(before);
	});

	it('out of time: the same, within the limit', async () => {
		vi.useFakeTimers();
		const started = start({ readLanguages: () => new Promise(() => {}), timeoutMs: 3000 });
		await vi.advanceTimersByTimeAsync(3000);
		const { trial, forget } = await started;
		expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
		expect(forget).not.toHaveBeenCalled();
	});

	describe('the routes it reads', () => {
		it('server: the two administrator routes, with the client header and the credential', async () => {
			const fetchMock = vi.fn(async (url: string) =>
				Response.json(url.endsWith('/languages') ? LANGUAGES : ROWS)
			);
			vi.stubGlobal('fetch', fetchMock);
			const { trial } = await start({ readLanguages: undefined, readRows: undefined });
			expect(trial.messageTrial().status).toBe('on');
			expect(fetchMock.mock.calls.map(([url]) => url).sort()).toEqual([
				'/api/message-overrides/languages',
				'/api/message-overrides/rows'
			]);
			for (const [, init] of fetchMock.mock.calls as unknown as [string, RequestInit][]) {
				expect(init.headers).toEqual({
					'X-Banto-Client': 'banto',
					Authorization: 'Bearer token-1'
				});
				expect(init.cache).toBe('no-store');
				expect(init.method).toBeUndefined();
			}
		});

		it('server: a 403 ends it', async () => {
			vi.stubGlobal(
				'fetch',
				vi.fn(async () => Response.json({ kind: 'forbidden' }, { status: 403 }))
			);
			const { trial, forget } = await start({ readLanguages: undefined, readRows: undefined });
			expect(trial.messageTrial()).toEqual({ status: 'off' });
			expect(forget).toHaveBeenCalledTimes(1);
		});
	});

	describe('ending with the session', () => {
		const active = (owner: string | null) => ({ status: 'active' as const, owner });

		it('decides nothing without a trial', async () => {
			const trial = await load();
			expect(trial.trialSessionEnded({ status: 'none', owner: null })).toBe(false);
			expect(trial.endMessageTrial()).toBe(false);
		});

		it('a logout or an expired session ends it: the texts leave the memory at once', async () => {
			const { trial, runtime, language, forget } = await start();
			expect(trial.trialSessionEnded({ status: 'unknown', owner: null })).toBe(false);
			expect(trial.trialSessionEnded(active('u1'))).toBe(false);
			expect(trial.trialSessionEnded({ status: 'unknown', owner: null })).toBe(false);
			expect(trial.trialSessionEnded(active('u1'))).toBe(false);
			expect(trial.trialSessionEnded({ status: 'none', owner: null })).toBe(true);

			expect(trial.endMessageTrial()).toBe(true); // the caller reloads
			expect(forget).toHaveBeenCalledTimes(1);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
			// What is rendered from now on (the login screen) has the usual texts and language.
			expect(runtime.overrideMessage('common.save', 'en')).toBe('Keep');
			expect(runtime.overrideMessage('common.cancel', 'en')).toBeUndefined();
			expect(language.trialLanguage()).toBeNull();
			expect(language.paraglideLocale()).toBe('ja');
			expect(root.lang).toBe('ja');
			expect(trial.trialSessionEnded({ status: 'none', owner: null })).toBe(false);
			expect(trial.endMessageTrial()).toBe(false);
		});

		it('another user ends it, also one confirmed before this page saw the first', async () => {
			const { trial } = await start();
			expect(trial.trialSessionEnded(active('u1'))).toBe(false);
			expect(trial.trialSessionEnded(active('u2'))).toBe(true);
			expect(trial.trialSessionEnded(active(null))).toBe(true);
		});

		it('a session that is over before it was ever confirmed ends it too', async () => {
			const { trial } = await start();
			expect(trial.trialSessionEnded({ status: 'none', owner: null })).toBe(true);
		});

		it('a trial that could not be read is forgotten as well, without a reload', async () => {
			const { trial, forget } = await start({
				readRows: async () => Promise.reject(new TypeError('Failed to fetch'))
			});
			expect(trial.trialSessionEnded({ status: 'none', owner: null })).toBe(true);
			expect(trial.endMessageTrial()).toBe(false);
			expect(forget).toHaveBeenCalledTimes(1);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
		});
	});
});
