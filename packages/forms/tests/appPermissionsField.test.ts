// @vitest-environment jsdom
/**
 * `AppPermissionsField` (Issue #1195 段 B5b): groups by app kind, saves one
 * kind at a time with the account's version, waits for the host to hand over
 * the refreshed account, and reports 409 / 422 / 403 as they come.
 */
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AppPermissionsField from '../src/fields/AppPermissionsField.svelte';
import AppPermissionsHarness from './AppPermissionsHarness.svelte';
import {
	groupByKind,
	kindOf,
	rowsOf,
	sameKeys,
	type AppPermissionsClient
} from '../src/fields/appPermissions';

afterEach(cleanup);

const APPS = [
	{ aud: 'wh:main', label: '倉庫', active: true },
	{ aud: 'wh:sub', label: '第二倉庫', active: false },
	{ aud: 'mes:1', label: '製造', active: true }
];
const CATALOGS: Record<string, { key: string; labelKey: string; descriptionKey: string }[]> = {
	'wh:main': [
		{ key: 'wh.stock.read', labelKey: 'a', descriptionKey: 'b' },
		{ key: 'wh.stock.write', labelKey: 'a', descriptionKey: 'b' }
	],
	'wh:sub': [{ key: 'wh.stock.read', labelKey: 'a', descriptionKey: 'b' }],
	'mes:1': [
		{ key: 'mes.run', labelKey: 'a', descriptionKey: 'b' },
		{ key: 'mes.stop', labelKey: 'a', descriptionKey: 'b' }
	]
};

function makeClient(overrides: Partial<AppPermissionsClient> = {}): AppPermissionsClient {
	return {
		listApps: vi.fn(async () => APPS),
		appPermissions: vi.fn(async (aud: string) => CATALOGS[aud] ?? []),
		setAccountPermissions: vi.fn(async () => ({ added: ['wh.stock.write'], removed: [] })),
		...overrides
	};
}

function rejection(body: unknown): Error {
	return Object.assign(new Error('rejected'), { body });
}

const account = (over: Partial<{ id: number; version: number; permissions: string[] }> = {}) => ({
	id: 5,
	version: 2,
	permissions: ['wh.stock.read', 'other.x'],
	...over
});

const box = (el: HTMLElement, key: string): HTMLInputElement => {
	const found = el.querySelector<HTMLInputElement>(`input[value="${key}"]`);
	if (!found) throw new Error(`no checkbox ${key}`);
	return found;
};

const group = async (kind: string): Promise<HTMLElement> => {
	const el = await waitFor(() => {
		const found = document.querySelector<HTMLElement>(`fieldset[data-kind="${kind}"]`);
		if (!found) throw new Error('no group');
		return found;
	});
	return el;
};

describe('pure helpers', () => {
	it('kindOf takes the first segment', () => {
		expect(kindOf('wh.a.b')).toBe('wh');
		expect(kindOf('wh:main')).toBe('wh');
	});

	it('groupByKind merges the apps of one kind and dedupes permissions', () => {
		const groups = groupByKind(
			APPS,
			APPS.map((a) => CATALOGS[a.aud])
		);
		expect(groups.map((g) => g.kind)).toEqual(['wh', 'mes']);
		expect(groups[0].apps.map((a) => a.aud)).toEqual(['wh:main', 'wh:sub']);
		expect(groups[0].entries.map((e) => e.key)).toEqual(['wh.stock.read', 'wh.stock.write']);
	});

	it('rowsOf adds held keys nobody delivers, sorted, and ignores other kinds', () => {
		const [wh] = groupByKind(
			APPS,
			APPS.map((a) => CATALOGS[a.aud])
		);
		const rows = rowsOf(wh, ['wh.old.b', 'wh.old.a', 'wh.stock.read', 'mes.run']);
		expect(rows.map((r) => [r.key, r.delivered])).toEqual([
			['wh.stock.read', true],
			['wh.stock.write', true],
			['wh.old.a', false],
			['wh.old.b', false]
		]);
	});

	it('groupByKind offers only what active apps delivered; the rest is kept apart', () => {
		const [wh] = groupByKind(APPS, [
			CATALOGS['wh:main'],
			[...CATALOGS['wh:sub'], { key: 'wh.sub.only', labelKey: 'a', descriptionKey: 'b' }],
			CATALOGS['mes:1']
		]);
		// The inactive app is still named; what only it delivered cannot be granted.
		expect(wh.apps.map((a) => a.aud)).toEqual(['wh:main', 'wh:sub']);
		expect(wh.entries.map((e) => e.key)).toEqual(['wh.stock.read', 'wh.stock.write']);
		expect(wh.inactiveEntries.map((e) => e.key)).toEqual(['wh.sub.only']);
		// Not held: no row. Held: a row that is not delivered (removable), with its entry for the text.
		expect(rowsOf(wh, []).map((r) => r.key)).toEqual(['wh.stock.read', 'wh.stock.write']);
		const held = rowsOf(wh, ['wh.sub.only']).find((r) => r.key === 'wh.sub.only');
		expect(held?.delivered).toBe(false);
		expect(held?.entry?.key).toBe('wh.sub.only');
	});

	it('sameKeys ignores order and duplicates', () => {
		expect(sameKeys(['a', 'b'], ['b', 'a', 'a'])).toBe(true);
		expect(sameKeys(['a'], ['a', 'b'])).toBe(false);
	});
});

describe('AppPermissionsField', () => {
	it('draws one labelled group per kind with the held permissions checked', async () => {
		render(AppPermissionsField, { client: makeClient(), account: account() });
		const wh = await group('wh');
		expect(within(wh).getByText('倉庫・第二倉庫（wh）')).toBeTruthy();
		expect(within(wh).getByText('無効')).toBeTruthy();
		expect((box(wh, 'wh.stock.read') as HTMLInputElement).checked).toBe(true);
		expect((box(wh, 'wh.stock.write') as HTMLInputElement).checked).toBe(false);
		const mes = await group('mes');
		expect((box(mes, 'mes.run') as HTMLInputElement).checked).toBe(false);
		expect(document.querySelectorAll('fieldset > legend').length).toBe(2);
	});

	it('saves only the kind, with the full set of that kind and the version', async () => {
		const client = makeClient();
		const onsaved = vi.fn();
		render(AppPermissionsField, { client, account: account(), onsaved });
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		await waitFor(() => expect(client.setAccountPermissions).toHaveBeenCalledTimes(1));
		expect(client.setAccountPermissions).toHaveBeenCalledWith(5, {
			kind: 'wh',
			permissions: ['wh.stock.read', 'wh.stock.write'],
			version: 2
		});
		await waitFor(() => expect(onsaved).toHaveBeenCalledTimes(1));
		expect(onsaved.mock.calls[0][1]).toBe('wh');
	});

	it('does not call the client when nothing changed', async () => {
		const client = makeClient();
		render(AppPermissionsField, { client, account: account() });
		const wh = await group('wh');
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		expect(client.setAccountPermissions).not.toHaveBeenCalled();
		expect(within(wh).getByRole('status').textContent).toBe('変更はありません');
	});

	it('keeps its controls off until the host hands over a newer version', async () => {
		const client = makeClient();
		render(AppPermissionsHarness, {
			client,
			initial: account(),
			next: account({ version: 3, permissions: ['wh.stock.read', 'wh.stock.write'] })
		});
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		await waitFor(() => expect(box(wh, 'wh.stock.read').disabled).toBe(true));
		expect(within(wh).getByRole('status').textContent).toContain('最新の状態を読み込んでいます');
		// A click on the (still focusable) save button does nothing while waiting.
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		expect(client.setAccountPermissions).toHaveBeenCalledTimes(1);
		await fireEvent.click(screen.getByTestId('refresh'));
		await waitFor(() => expect(box(wh, 'wh.stock.read').disabled).toBe(false));
		expect(box(wh, 'wh.stock.write').checked).toBe(true);
	});

	it('on a 409 shows the conflict, offers a reload, and drops the drafts once the version moves', async () => {
		const client = makeClient({
			setAccountPermissions: vi.fn(async () => {
				throw rejection({ kind: 'conflict', message: 'stale' });
			})
		});
		const onreload = vi.fn();
		render(AppPermissionsHarness, {
			client,
			initial: account(),
			next: account({ version: 3, permissions: ['wh.stock.read'] }),
			onreload
		});
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		const alert = await within(wh).findByRole('alert');
		expect(alert.textContent).toContain('他の人が先に変更しました');
		expect(box(wh, 'wh.stock.read').disabled).toBe(true);
		await fireEvent.click(within(wh).getByRole('button', { name: '読み直す' }));
		expect(onreload).toHaveBeenCalledTimes(1);
		await fireEvent.click(screen.getByTestId('refresh'));
		await waitFor(() => expect(box(wh, 'wh.stock.write').disabled).toBe(false));
		expect(box(wh, 'wh.stock.write').checked).toBe(false);
		expect(within(wh).queryByRole('alert')).toBeNull();
	});

	it('shows the first field message of a 422 and the forbidden text of a 403', async () => {
		const setAccountPermissions = vi
			.fn()
			.mockRejectedValueOnce(
				rejection({
					kind: 'validation',
					field_errors: [{ field: 'permissions', message: '載り切りません' }]
				})
			)
			.mockRejectedValueOnce(rejection({ kind: 'forbidden' }));
		render(AppPermissionsField, {
			client: makeClient({ setAccountPermissions }),
			account: account()
		});
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		expect((await within(wh).findByRole('alert')).textContent).toBe(
			'保存できません: 載り切りません'
		);
		// The drafts survive a refusal and the controls stay usable.
		expect((box(wh, 'wh.stock.write') as HTMLInputElement).checked).toBe(true);
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		await waitFor(() =>
			expect(within(wh).getByRole('alert').textContent).toBe('この操作をする権限がありません')
		);
	});

	it('shows a held permission nobody delivers, and lets it be removed', async () => {
		const client = makeClient();
		render(AppPermissionsField, {
			client,
			account: account({ permissions: ['wh.stock.read', 'wh.gone'] })
		});
		const wh = await group('wh');
		const gone = box(wh, 'wh.gone') as HTMLInputElement;
		expect(within(wh).getByText('届いていません')).toBeTruthy();
		expect(gone.getAttribute('aria-describedby')).toBeTruthy();
		await fireEvent.click(gone);
		// The row stays while unchecked.
		expect(box(wh, 'wh.gone')).toBeTruthy();
		await fireEvent.click(within(wh).getByRole('button', { name: 'wh の権限を保存' }));
		await waitFor(() => expect(client.setAccountPermissions).toHaveBeenCalled());
		expect(
			(client.setAccountPermissions as ReturnType<typeof vi.fn>).mock.calls[0][1].permissions
		).toEqual(['wh.stock.read']);
	});

	it('uses entryText for the label and the description', async () => {
		render(AppPermissionsField, {
			client: makeClient(),
			account: account(),
			entryText: (entry: { key: string }) => ({
				label: `L:${entry.key}`,
				description: `D:${entry.key}`
			})
		});
		const wh = await group('wh');
		const label = within(wh).getByText('L:wh.stock.read');
		const input = label.closest('label')!.querySelector('input')!;
		const descId = input.getAttribute('aria-describedby');
		expect(descId).toBeTruthy();
		expect(document.getElementById(descId as string)?.textContent).toBe('D:wh.stock.read');
	});

	it('shows a load failure with a reload button that tries again', async () => {
		const listApps = vi
			.fn()
			.mockRejectedValueOnce(new Error('接続できません'))
			.mockResolvedValueOnce(APPS);
		render(AppPermissionsField, { client: makeClient({ listApps }), account: account() });
		const alert = await screen.findByRole('alert');
		expect(alert.textContent).toContain('接続できません');
		await fireEvent.click(screen.getByRole('button', { name: '読み直す' }));
		await group('wh');
		expect(listApps).toHaveBeenCalledTimes(2);
	});

	it('says so when no app has joined', async () => {
		render(AppPermissionsField, {
			client: makeClient({ listApps: vi.fn(async () => []) }),
			account: account()
		});
		expect(await screen.findByText('参加しているアプリがありません')).toBeTruthy();
	});

	const save = (el: HTMLElement, kind: string) =>
		fireEvent.click(within(el).getByRole('button', { name: `${kind} の権限を保存` }));

	it('keeps the drafts of the other kinds when the same account is read again after a save', async () => {
		const client = makeClient();
		render(AppPermissionsHarness, {
			client,
			initial: account({ permissions: ['wh.stock.read'] }),
			// The same id, read again after the save of `wh`.
			next: account({ version: 3, permissions: ['wh.stock.read', 'wh.stock.write'] })
		});
		const wh = await group('wh');
		const mes = await group('mes');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(box(mes, 'mes.run'));
		await save(wh, 'wh');
		await waitFor(() => expect(box(wh, 'wh.stock.read').disabled).toBe(true));
		await fireEvent.click(screen.getByTestId('refresh'));
		await waitFor(() => expect(box(mes, 'mes.run').disabled).toBe(false));
		// The unsaved draft of `mes` is still there, and goes out with the new version.
		expect(box(mes, 'mes.run').checked).toBe(true);
		expect(within(mes).queryByRole('alert')).toBeNull();
		await save(mes, 'mes');
		await waitFor(() => expect(client.setAccountPermissions).toHaveBeenCalledTimes(2));
		expect(client.setAccountPermissions).toHaveBeenLastCalledWith(5, {
			kind: 'mes',
			permissions: ['mes.run'],
			version: 3
		});
	});

	it('keeps the drafts when the same account is handed over again unchanged', async () => {
		render(AppPermissionsHarness, {
			client: makeClient(),
			initial: account(),
			next: account()
		});
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(screen.getByTestId('refresh'));
		await new Promise((resolve) => setTimeout(resolve, 0));
		expect(box(wh, 'wh.stock.write').checked).toBe(true);
	});

	it('drops the draft of a kind somebody else changed, with an alert, and keeps the others', async () => {
		const client = makeClient();
		render(AppPermissionsHarness, {
			client,
			initial: account({ permissions: ['wh.stock.read', 'mes.run'] }),
			// After the save of `wh`: another admin took `mes.run` away meanwhile.
			next: account({ version: 4, permissions: ['wh.stock.read', 'wh.stock.write'] })
		});
		const wh = await group('wh');
		const mes = await group('mes');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		// The stale draft of `mes`: [mes.run, mes.stop], made while `mes.run` was held.
		await fireEvent.click(box(mes, 'mes.stop'));
		await save(wh, 'wh');
		await waitFor(() => expect(box(wh, 'wh.stock.read').disabled).toBe(true));
		await fireEvent.click(screen.getByTestId('refresh'));
		const alert = await within(mes).findByRole('alert');
		expect(alert.textContent).toContain('他の人がこの種類の権限を変更した');
		// The draft is gone: the boxes show the server's state, and are usable again.
		expect(box(mes, 'mes.run').checked).toBe(false);
		expect(box(mes, 'mes.stop').checked).toBe(false);
		expect(box(mes, 'mes.stop').disabled).toBe(false);
		// The removed permission is not sent back.
		await save(mes, 'mes');
		expect(client.setAccountPermissions).toHaveBeenCalledTimes(1);
		expect(within(mes).getByRole('status').textContent).toBe('変更はありません');
		// Editing again works from the new state.
		await fireEvent.click(box(mes, 'mes.stop'));
		await save(mes, 'mes');
		await waitFor(() => expect(client.setAccountPermissions).toHaveBeenCalledTimes(2));
		expect(client.setAccountPermissions).toHaveBeenLastCalledWith(5, {
			kind: 'mes',
			permissions: ['mes.stop'],
			version: 4
		});
	});

	it('drops every draft when another account is shown', async () => {
		render(AppPermissionsHarness, {
			client: makeClient(),
			initial: account(),
			next: account({ id: 6, version: 2, permissions: ['wh.stock.read'] })
		});
		const wh = await group('wh');
		await fireEvent.click(box(wh, 'wh.stock.write'));
		await fireEvent.click(screen.getByTestId('refresh'));
		await waitFor(() => expect(box(wh, 'wh.stock.write').checked).toBe(false));
	});

	for (const outcome of ['success', 'conflict'] as const) {
		it(`ignores the ${outcome} of a save that was sent for the previous account`, async () => {
			let settle: () => void = () => {};
			const setAccountPermissions = vi.fn(
				() =>
					new Promise<{ added: string[]; removed: string[] }>((resolve, reject) => {
						settle = () =>
							outcome === 'success'
								? resolve({ added: ['wh.stock.write'], removed: [] })
								: reject(rejection({ kind: 'conflict', message: 'stale' }));
					})
			);
			const onsaved = vi.fn();
			const onreload = vi.fn();
			render(AppPermissionsHarness, {
				client: makeClient({ setAccountPermissions }),
				initial: account(),
				next: account({ id: 6, version: 9, permissions: ['mes.run'] }),
				onsaved,
				onreload
			});
			const wh = await group('wh');
			await fireEvent.click(box(wh, 'wh.stock.write'));
			await save(wh, 'wh');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(1));
			// The host shows another account while the save is on its way.
			await fireEvent.click(screen.getByTestId('refresh'));
			await waitFor(() => expect(box(wh, 'wh.stock.read').checked).toBe(false));
			expect(box(wh, 'wh.stock.read').disabled).toBe(false);
			settle();
			await new Promise((resolve) => setTimeout(resolve, 0));
			// Nothing of the old answer reaches the account on screen.
			expect(onsaved).not.toHaveBeenCalled();
			expect(box(wh, 'wh.stock.read').disabled).toBe(false);
			expect(box(wh, 'wh.stock.write').checked).toBe(false);
			expect(within(wh).queryByRole('alert')).toBeNull();
			expect(within(wh).getByRole('status').textContent?.trim()).toBe('');
			expect(within(wh).queryByRole('button', { name: '読み直す' })).toBeNull();
			// The account on screen can be saved with its own id and version.
			await fireEvent.click(box(wh, 'wh.stock.write'));
			await save(wh, 'wh');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(2));
			expect(setAccountPermissions.mock.calls[1]).toEqual([
				6,
				{ kind: 'wh', permissions: ['wh.stock.write'], version: 9 }
			]);
		});
	}

	describe('a newer version of the same account arrives before the answer of the save', () => {
		// The host's periodic read hands over v3 while the save sent with v2 is
		// still on its way.
		const pendingSave = (outcome: 'success' | 'conflict') => {
			let settle: () => void = () => {};
			const setAccountPermissions = vi.fn(
				() =>
					new Promise<{ added: string[]; removed: string[] }>((resolve, reject) => {
						settle = () =>
							outcome === 'success'
								? resolve({ added: ['wh.stock.write'], removed: [] })
								: reject(rejection({ kind: 'conflict', message: 'stale' }));
					})
			);
			return { setAccountPermissions, settle: () => settle() };
		};

		it('does not wait for a refresh after the success: the controls stay on', async () => {
			const { setAccountPermissions, settle } = pendingSave('success');
			const onsaved = vi.fn();
			render(AppPermissionsHarness, {
				client: makeClient({ setAccountPermissions }),
				initial: account({ permissions: ['wh.stock.read'] }),
				// What the save made, read by the host before the answer came.
				next: account({ version: 3, permissions: ['wh.stock.read', 'wh.stock.write'] }),
				onsaved
			});
			const wh = await group('wh');
			const mes = await group('mes');
			await fireEvent.click(box(wh, 'wh.stock.write'));
			await save(wh, 'wh');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(1));
			await fireEvent.click(screen.getByTestId('refresh'));
			// Still saving: the answer has not come.
			expect(box(wh, 'wh.stock.read').disabled).toBe(true);
			settle();
			await waitFor(() => expect(box(wh, 'wh.stock.read').disabled).toBe(false));
			expect(within(wh).getByRole('status').textContent?.trim()).toBe('保存しました');
			expect(box(wh, 'wh.stock.write').checked).toBe(true);
			expect(onsaved).toHaveBeenCalledTimes(1);
			// The host's read after `onsaved` returns the same v3: nothing is stuck.
			await fireEvent.click(screen.getByTestId('refresh'));
			await new Promise((resolve) => setTimeout(resolve, 0));
			expect(box(wh, 'wh.stock.read').disabled).toBe(false);
			// The next save goes out with the newer version.
			await fireEvent.click(box(mes, 'mes.run'));
			await save(mes, 'mes');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(2));
			expect(setAccountPermissions.mock.calls[1]).toEqual([
				5,
				{ kind: 'mes', permissions: ['mes.run'], version: 3 }
			]);
		});

		it('does not lock on a 409: the newer account is already shown', async () => {
			const { setAccountPermissions, settle } = pendingSave('conflict');
			const onreload = vi.fn();
			render(AppPermissionsHarness, {
				client: makeClient({ setAccountPermissions }),
				initial: account({ permissions: ['wh.stock.read'] }),
				// Somebody else changed `mes`; `wh` is as the draft began.
				next: account({ version: 3, permissions: ['wh.stock.read', 'mes.run'] }),
				onreload
			});
			const wh = await group('wh');
			await fireEvent.click(box(wh, 'wh.stock.write'));
			await save(wh, 'wh');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(1));
			await fireEvent.click(screen.getByTestId('refresh'));
			settle();
			const alert = await within(wh).findByRole('alert');
			expect(alert.textContent).toContain('他の人が先に変更しました');
			expect(box(wh, 'wh.stock.read').disabled).toBe(false);
			expect(within(wh).queryByRole('button', { name: '読み直す' })).toBeNull();
			// The draft is kept and can be sent again, with the newer version.
			expect(box(wh, 'wh.stock.write').checked).toBe(true);
			await save(wh, 'wh');
			await waitFor(() => expect(setAccountPermissions).toHaveBeenCalledTimes(2));
			expect(setAccountPermissions.mock.calls[1]).toEqual([
				5,
				{ kind: 'wh', permissions: ['wh.stock.read', 'wh.stock.write'], version: 3 }
			]);
		});
	});

	describe('an app kind named like a property of Object.prototype', () => {
		const KINDS = ['constructor', '__proto__', 'toString'];
		const entry = (key: string) => ({ key, labelKey: 'a', descriptionKey: 'b' });
		const apps = KINDS.map((kind) => ({ aud: `${kind}:1`, label: kind, active: true }));
		const client = () =>
			makeClient({
				listApps: vi.fn(async () => apps),
				appPermissions: vi.fn(async (aud: string) => {
					const kind = kindOf(aud);
					return [entry(`${kind}.read`), entry(`${kind}.write`)];
				}),
				setAccountPermissions: vi.fn(async (_id: number, input: { kind: string }) => ({
					added: [`${input.kind}.write`],
					removed: []
				}))
			});

		it('groupByKind keeps each such kind as its own group', () => {
			const groups = groupByKind(
				apps,
				KINDS.map((kind) => [entry(`${kind}.read`), entry(`${kind}.write`)])
			);
			expect(groups.map((g) => g.kind)).toEqual(KINDS);
			expect(groups.map((g) => g.entries.map((e) => e.key))).toEqual(
				KINDS.map((kind) => [`${kind}.read`, `${kind}.write`])
			);
		});

		for (const kind of KINDS) {
			it(`draws, edits and saves the kind ${kind}`, async () => {
				const c = client();
				render(AppPermissionsHarness, {
					client: c,
					initial: account({ permissions: [`${kind}.read`] }),
					next: account({ version: 3, permissions: [`${kind}.read`, `${kind}.write`] })
				});
				const el = await group(kind);
				// Only what the account holds is checked, and no line is shown.
				expect(box(el, `${kind}.read`).checked).toBe(true);
				expect(box(el, `${kind}.write`).checked).toBe(false);
				expect(within(el).getByRole('status').textContent?.trim()).toBe('');
				for (const other of KINDS.filter((k) => k !== kind)) {
					const otherEl = await group(other);
					expect(box(otherEl, `${other}.read`).checked).toBe(false);
					expect(box(otherEl, `${other}.write`).checked).toBe(false);
				}
				// Nothing changed yet: no call.
				await save(el, kind);
				expect(c.setAccountPermissions).not.toHaveBeenCalled();
				expect(within(el).getByRole('status').textContent).toBe('変更はありません');
				await fireEvent.click(box(el, `${kind}.write`));
				expect(box(el, `${kind}.write`).checked).toBe(true);
				expect(within(el).getByRole('status').textContent?.trim()).toBe('');
				await save(el, kind);
				await waitFor(() => expect(c.setAccountPermissions).toHaveBeenCalledTimes(1));
				expect(c.setAccountPermissions).toHaveBeenLastCalledWith(5, {
					kind,
					permissions: [`${kind}.read`, `${kind}.write`],
					version: 2
				});
				await waitFor(() =>
					expect(within(el).getByRole('status').textContent).toContain(
						'最新の状態を読み込んでいます'
					)
				);
				await fireEvent.click(screen.getByTestId('refresh'));
				await waitFor(() => expect(box(el, `${kind}.read`).disabled).toBe(false));
				expect(box(el, `${kind}.write`).checked).toBe(true);
				// Unchecking it again is a draft of this kind only, and it goes out.
				await fireEvent.click(box(el, `${kind}.write`));
				await save(el, kind);
				await waitFor(() => expect(c.setAccountPermissions).toHaveBeenCalledTimes(2));
				expect(c.setAccountPermissions).toHaveBeenLastCalledWith(5, {
					kind,
					permissions: [`${kind}.read`],
					version: 3
				});
			});
		}
	});

	describe('what only an inactive app delivered', () => {
		const client = () =>
			makeClient({
				appPermissions: vi.fn(async (aud: string) =>
					aud === 'wh:sub'
						? [...CATALOGS[aud], { key: 'wh.sub.only', labelKey: 'a', descriptionKey: 'b' }]
						: (CATALOGS[aud] ?? [])
				)
			});

		it('is not offered as a new grant, while the app is still named', async () => {
			render(AppPermissionsField, { client: client(), account: account() });
			const wh = await group('wh');
			expect(within(wh).getByText('倉庫・第二倉庫（wh）')).toBeTruthy();
			expect(wh.querySelector('input[value="wh.sub.only"]')).toBeNull();
			expect(wh.querySelectorAll('input[type="checkbox"]').length).toBe(2);
		});

		it('stays removable when the account already holds it', async () => {
			const c = client();
			render(AppPermissionsField, {
				client: c,
				account: account({ permissions: ['wh.stock.read', 'wh.sub.only'] })
			});
			const wh = await group('wh');
			const only = box(wh, 'wh.sub.only');
			expect(only.checked).toBe(true);
			expect(within(wh).getByText('届いていません')).toBeTruthy();
			expect(only.getAttribute('aria-describedby')).toBeTruthy();
			await fireEvent.click(only);
			await save(wh, 'wh');
			await waitFor(() => expect(c.setAccountPermissions).toHaveBeenCalled());
			expect(c.setAccountPermissions).toHaveBeenCalledWith(5, {
				kind: 'wh',
				permissions: ['wh.stock.read'],
				version: 2
			});
		});
	});
});
