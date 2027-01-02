/**
 * Trying an added language out on one tab (ADR-0044 "試し表示"): which rows
 * are used, every way the read can end, that nothing is stored, that the
 * texts reach only the session that was allowed to read them, and that the
 * trial ends with that session. The tab's choice itself (`?banto-messages=try:<code>`)
 * is tested with the loader (`messageOverridesLoader.test.ts`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
	AuthProvider,
	CredentialRevision,
	Identity,
	ResolvedAuth,
	SessionKind
} from '@banto/admin-core';
import type { LoadTrialOptions } from './messageTrial';
// Loaded once up front too: the tests import fresh copies (`load`), and the
// first of them also paid for transforming the whole graph, inside its 5 s
// timeout. Loading at collection has no timeout.
import './messageTrial';

const tauri = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: tauri.invoke }));
vi.mock('@banto/admin-core', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/admin-core')>()),
	getAuthProvider: () => ({ getToken: () => 'token-1' })
}));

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

const ADMIN: Identity = { id: '1', name: 'Admin', role: 'admin', accountId: 'uid-1' };
/** The same account after an administrator took its role away. */
const DEMOTED: Identity = { ...ADMIN, role: 'viewer' };
const OTHER_ADMIN: Identity = { id: '2', name: 'Other', role: 'admin', accountId: 'uid-2' };

/**
 * A session the test steers, behind the real session controller. `who` is
 * what the server answers a confirmation with from now on; `change()` is a
 * credential that was replaced (a login or logout, here or on another tab).
 */
async function sessionOf(who: Identity | null | 'down' | 'hangs' = ADMIN, kind?: SessionKind) {
	const { createSessionController } = await import('@banto/admin-core');
	let revision = 1;
	const listeners = new Set<() => void>();
	const rev = () => `${revision}.0` as CredentialRevision;
	/** Answers that wait for the test (`who: 'hangs'`). */
	const hanging: Array<(who: Identity) => void> = [];
	const s = {
		who,
		probes: 0,
		hanging,
		change(next: typeof who) {
			s.who = next;
			revision += 1;
			for (const listener of [...listeners]) listener();
		}
	};
	const auth: AuthProvider = {
		login: async () => ({ success: true }),
		logout: async () => {},
		resolve: async (): Promise<ResolvedAuth> => {
			s.probes += 1;
			const checked = rev();
			const active = (identity: Identity): ResolvedAuth => ({
				status: 'active',
				checked,
				current: checked,
				identity: { ...identity },
				kind
			});
			if (s.who === 'down') throw new Error('500');
			if (s.who === 'hangs') return new Promise((done) => hanging.push((as) => done(active(as))));
			return s.who === null ? { status: 'none', checked, current: checked } : active(s.who);
		},
		credentialRevision: rev,
		onCredentialChanged(listener) {
			listeners.add(listener);
			return () => listeners.delete(listener);
		}
	};
	const controller = createSessionController(auth, { onNone: () => {}, onActive: () => {} });
	return Object.assign(s, { controller });
}
type Session = Awaited<ReturnType<typeof sessionOf>>;

describe('startMessageTrial', () => {
	const USUAL = {
		en: { 'common.save': 'Keep', 'common.close': 'Shut' },
		de: { 'common.save': 'x' }
	};
	/** What `setMessageOverrides` was given, call by call. */
	const givenTexts = (spy: { mock: { calls: unknown[][] } }) =>
		spy.mock.calls.map(([overrides]) => JSON.stringify(overrides));

	async function prepare(session?: Session) {
		const trial = await load();
		const runtime = await import('./messageOverrides');
		const language = await import('./displayLanguage');
		// What the ordinary read did before: its texts, and the published languages.
		runtime.setMessageOverrides(USUAL);
		language.setAddedLanguages([DE]);
		const applied = vi.spyOn(runtime, 'setMessageOverrides');
		const forget = vi.fn();
		const reload = vi.fn<(confirming: () => boolean) => void>();
		const before = new Map(local);
		const s = session ?? (await sessionOf());
		const run = (
			over: Partial<LoadTrialOptions> = {},
			usual: Promise<typeof USUAL | null> = Promise.resolve(USUAL)
		) =>
			trial.startMessageTrial({
				code: 'fr',
				fingerprint: FP,
				mode: 'server',
				usual,
				forget,
				reload,
				controller: s.controller,
				readLanguages: async () => LANGUAGES,
				readRows: async () => ROWS,
				...over
			});
		/** No text of the language in preparation was ever handed to the page. */
		const expectNeverShown = () => {
			for (const given of givenTexts(applied)) expect(given).not.toContain('Enregistrer');
			expect(runtime.overrideMessage('common.save', 'en')).toBe('Keep');
			expect(language.trialLanguage()).toBeNull();
		};
		return { trial, runtime, language, applied, forget, reload, before, s, run, expectNeverShown };
	}
	async function start(
		over: Partial<LoadTrialOptions> = {},
		usual: Promise<typeof USUAL | null> = Promise.resolve(USUAL),
		session?: Session
	) {
		const prepared = await prepare(session);
		await prepared.run(over, usual);
		return prepared;
	}
	/** The trial left nothing in localStorage (the cache of the language, its hint, a copy of the texts). */
	const expectNothingStored = (before: Map<string, string>) => {
		expect([...local]).toEqual([...before]);
		expect(session.size).toBe(0);
	};

	it('shows the language on top of the usual texts, in memory only', async () => {
		local.set('banto.locale', 'ja');
		const { trial, runtime, language, applied, forget, before, s } = await start();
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
		// The session was confirmed before the read and again before the texts were shown.
		expect(s.probes).toBe(2);
		expect(givenTexts(applied).filter((given) => given.includes('Enregistrer'))).toHaveLength(1);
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

	describe('the session is confirmed before anything is read', () => {
		const readers = () => ({
			readLanguages: vi.fn(async () => LANGUAGES),
			readRows: vi.fn(async () => ROWS)
		});

		it.each([
			['nobody is signed in', null],
			['not an administrator', DEMOTED]
		] as const)('%s: nothing is read, over without a word', async (_name, who) => {
			const read = readers();
			const { trial, forget, expectNeverShown } = await start(
				read,
				undefined,
				await sessionOf(who)
			);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
			expect(forget).toHaveBeenCalledTimes(1);
			expect(read.readLanguages).not.toHaveBeenCalled();
			expect(read.readRows).not.toHaveBeenCalled();
			expectNeverShown();
		});

		it('the session cannot be confirmed: nothing is read, the usual texts, the tab remembers', async () => {
			const read = readers();
			const { trial, forget, expectNeverShown } = await start(
				read,
				undefined,
				await sessionOf('down')
			);
			expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(forget).not.toHaveBeenCalled();
			expect(read.readRows).not.toHaveBeenCalled();
			expectNeverShown();
		});

		it("the desktop app's no-login session reads with the role that mode gives it", async () => {
			const admin = await start({}, undefined, await sessionOf(ADMIN, 'local'));
			expect(admin.trial.messageTrial().status).toBe('on');
			vi.resetModules();
			const viewer = await start({}, undefined, await sessionOf(DEMOTED, 'local'));
			expect(viewer.trial.messageTrial()).toEqual({ status: 'off' });
		});
	});

	describe('the texts are shown only to the session that read them', () => {
		/** Runs a trial during whose read `meanwhile` happens to the session. */
		async function readDuring(meanwhile: (s: Session) => void) {
			const prepared = await prepare();
			await prepared.run({
				readRows: async () => {
					meanwhile(prepared.s);
					return ROWS;
				}
			});
			return prepared;
		}

		it.each([
			['another user signed in (the credential was replaced)', (s) => s.change(OTHER_ADMIN)],
			['the server answers for another user', (s) => (s.who = OTHER_ADMIN)],
			["the user's administrator role was taken away", (s) => (s.who = DEMOTED)],
			['the session ended', (s) => s.change(null)]
		] as Array<[string, (s: Session) => void]>)(
			'%s while it was read: dropped, over without a word',
			async (_name, meanwhile) => {
				const { trial, forget, reload, expectNeverShown } = await readDuring(meanwhile);
				expect(trial.messageTrial()).toEqual({ status: 'off' });
				expect(forget).toHaveBeenCalledTimes(1);
				expect(reload).not.toHaveBeenCalled();
				expectNeverShown();
			}
		);

		it('the session cannot be confirmed again: dropped, the tab remembers', async () => {
			const { trial, forget, expectNeverShown } = await readDuring((s) => (s.who = 'down'));
			expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(forget).not.toHaveBeenCalled();
			expectNeverShown();
		});

		it('the session is being confirmed (unknown) when time runs out: dropped; the answer that comes later shows nothing', async () => {
			vi.useFakeTimers();
			const prepared = await prepare();
			const { trial, s, expectNeverShown } = prepared;
			const started = prepared.run({
				timeoutMs: 3000,
				readRows: async () => {
					s.change('hangs');
					return ROWS;
				}
			});
			await vi.advanceTimersByTimeAsync(2999);
			expect(s.controller.snapshot.status).toBe('unknown');
			expect(trial.messageTrial()).toEqual({ status: 'off' }); // not decided yet
			await vi.advanceTimersByTimeAsync(1);
			await started;
			expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			// The same administrator after all - too late for this page load.
			for (const answer of s.hanging.splice(0)) answer(ADMIN);
			await vi.advanceTimersByTimeAsync(0);
			expect(s.controller.snapshot.status).toBe('active');
			expect(trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expectNeverShown();
		});

		it('texts that arrive after the limit are not shown', async () => {
			vi.useFakeTimers();
			const prepared = await prepare();
			let arrive: (rows: unknown) => void = () => {};
			const started = prepared.run({
				timeoutMs: 3000,
				readRows: () => new Promise((done) => (arrive = done))
			});
			await vi.advanceTimersByTimeAsync(3000);
			await started;
			arrive(ROWS);
			await vi.advanceTimersByTimeAsync(1000);
			expect(prepared.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(prepared.s.probes).toBe(1); // nothing asked the session again either
			prepared.expectNeverShown();
		});
	});

	describe('once shown, it lasts only while that session is confirmed and allowed', () => {
		/** The page as it is right after the trial ended: back to the usual, in this very call stack. */
		const expectEndedNow = (p: Awaited<ReturnType<typeof prepare>>) => {
			// What is on screen still has the texts: the screen is hidden from this call on.
			expect(p.trial.messageTrial()).toEqual({ status: 'leaving' });
			expect(p.runtime.overrideMessage('common.save', 'en')).toBe('Keep');
			expect(p.runtime.overrideMessage('common.cancel', 'en')).toBeUndefined();
			expect(p.language.trialLanguage()).toBeNull();
			expect(p.language.paraglideLocale()).toBe('ja');
			expect(root.lang).toBe('ja');
			expect(p.forget).toHaveBeenCalledTimes(1);
			expect(p.reload).toHaveBeenCalledTimes(1);
		};

		it('decides nothing without a trial', async () => {
			const trial = await load();
			expect(trial.endMessageTrial()).toBe(false);
			expect(trial.messageTrial()).toEqual({ status: 'off' });
		});

		it('the same user confirmed again goes on, also when a confirmation fails', async () => {
			const p = await start();
			const changes = vi.fn();
			p.trial.onMessageTrialChange(changes);
			await p.s.controller.resolve(); // a new identity object, the same session
			p.s.who = 'down';
			expect((await p.s.controller.resolve()).outcome).toBe('unverified');
			p.s.who = ADMIN;
			await p.s.controller.resolve();
			expect(p.trial.messageTrial().status).toBe('on');
			expect(p.runtime.overrideMessage('common.save', 'en')).toBe('Enregistrer');
			expect(p.forget).not.toHaveBeenCalled();
			expect(p.reload).not.toHaveBeenCalled();
			expect(changes).not.toHaveBeenCalled();
		});

		it('a session that is being confirmed again (unknown) ends it at once; the page is loaded again once, after the confirmation', async () => {
			const p = await start();
			const changes = vi.fn();
			p.trial.onMessageTrialChange(changes);
			p.s.change(ADMIN); // synchronous: the controller holds the session as `unknown`
			expect(p.s.controller.snapshot.status).toBe('unknown');
			expectEndedNow(p);
			expect(changes).toHaveBeenCalledTimes(1);
			const [confirming] = p.reload.mock.calls[0];
			expect(confirming()).toBe(true);
			await p.s.controller.resolve();
			expect(confirming()).toBe(false);
			// The session is no longer followed: nothing more happens.
			p.s.change(null);
			await p.s.controller.resolve();
			expect(p.forget).toHaveBeenCalledTimes(1);
			expect(p.reload).toHaveBeenCalledTimes(1);
		});

		it.each([
			['a logout or an expired session', null],
			['another user', OTHER_ADMIN],
			["the same user without the administrator's role", DEMOTED]
		] as const)('%s ends it with the confirmation itself', async (_name, who) => {
			const p = await start();
			p.s.who = who;
			let seenByNextListener: string | undefined;
			// What runs right after the controller published (a route guard, a component) already has the usual texts.
			p.s.controller.subscribe(() => {
				seenByNextListener = p.runtime.overrideMessage('common.save', 'en');
			});
			await p.s.controller.resolve();
			expect(seenByNextListener).toBe('Keep');
			expectEndedNow(p);
			expect(p.reload.mock.calls[0][0]()).toBe(false);
		});

		it('the screen is told to hide in the very call that ends it, and a later change of the session reloads nothing more', async () => {
			const p = await start();
			let seenByListener: string | undefined;
			p.trial.onMessageTrialChange(() => {
				seenByListener = p.trial.messageTrial().status;
			});
			p.s.who = DEMOTED;
			await p.s.controller.resolve();
			expect(seenByListener).toBe('leaving');
			// Leaving is left by the reload only: nothing else turns it off or reloads again.
			expect(p.trial.endMessageTrial()).toBe(false);
			expect(p.trial.messageTrial()).toEqual({ status: 'leaving' });
			p.s.change(null);
			await p.s.controller.resolve();
			p.s.change(ADMIN);
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'leaving' });
			expect(p.reload).toHaveBeenCalledTimes(1);
			expect(p.forget).toHaveBeenCalledTimes(1);
		});

		it('an owner-less session of another login name is another user too', async () => {
			const first: Identity = { id: 'a', name: 'A', role: 'admin' };
			const p = await start({}, undefined, await sessionOf(first));
			expect(p.trial.messageTrial().status).toBe('on');
			p.s.who = { id: 'b', name: 'B', role: 'admin' };
			await p.s.controller.resolve();
			expectEndedNow(p);
		});
	});

	describe('a trial that could not be read keeps only the choice, and only for that session', () => {
		const unread = { readRows: async () => Promise.reject(new TypeError('Failed to fetch')) };

		it.each([
			['a logout or an expired session', null],
			['another user', OTHER_ADMIN],
			["the same user without the administrator's role", DEMOTED]
		] as const)('%s: forgotten, the band goes, no reload', async (_name, who) => {
			const p = await start(unread);
			const changes = vi.fn();
			p.trial.onMessageTrialChange(changes);
			p.s.change(who);
			// Being confirmed decides nothing about the choice.
			expect(p.s.controller.snapshot.status).toBe('unknown');
			expect(p.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(p.forget).not.toHaveBeenCalled();
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'off' });
			expect(p.forget).toHaveBeenCalledTimes(1);
			expect(changes).toHaveBeenCalledTimes(1);
			expect(p.reload).not.toHaveBeenCalled();
			expect(p.trial.endMessageTrial()).toBe(false);
			expect(p.forget).toHaveBeenCalledTimes(1);
		});

		it('the same user confirmed again keeps it, also after the credential was replaced', async () => {
			const p = await start(unread);
			await p.s.controller.resolve();
			p.s.change(ADMIN);
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			expect(p.forget).not.toHaveBeenCalled();
		});

		it('an owner-less session of another login name is another user', async () => {
			const p = await start(
				unread,
				undefined,
				await sessionOf({ id: 'a', name: 'A', role: 'admin' })
			);
			p.s.who = { id: 'a', name: 'A', role: 'admin' };
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			p.s.who = { id: 'b', name: 'B', role: 'admin' };
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'off' });
		});

		it('no session could be confirmed at the start: it stays with the first that may read, and goes with anybody else', async () => {
			const p = await start({}, undefined, await sessionOf('down'));
			expect(p.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			p.s.who = ADMIN;
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'failed', code: 'fr' });
			p.s.who = OTHER_ADMIN;
			await p.s.controller.resolve();
			expect(p.trial.messageTrial()).toEqual({ status: 'off' });
			expect(p.forget).toHaveBeenCalledTimes(1);

			vi.resetModules();
			const q = await start({}, undefined, await sessionOf('down'));
			q.s.who = DEMOTED;
			await q.s.controller.resolve();
			expect(q.trial.messageTrial()).toEqual({ status: 'off' });
			expect(q.forget).toHaveBeenCalledTimes(1);
		});
	});
});
