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
	'mes:1': [{ key: 'mes.run', labelKey: 'a', descriptionKey: 'b' }]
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

const account = (over: Partial<{ version: number; permissions: string[] }> = {}) => ({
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
});
