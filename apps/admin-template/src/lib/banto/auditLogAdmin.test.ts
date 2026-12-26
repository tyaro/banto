import {
	initBanto,
	type CredentialRevision,
	type DataProvider,
	type ListParams
} from '@banto/admin-core';
import { afterEach, describe, expect, it, vi } from 'vitest';
// Warm the Paraglide import: its cold load is slow, and the first test would pay it
// inside its own timeout (the Admin modules read their sentences from it).
import './clientText';

/**
 * Issue #248: `listAuditLog` carries the snapshot boundary on both paths -
 * REST as `?asOfId=` (the body stays `ListParams`), Tauri as the command's
 * `asOfId` argument - and leaves it out entirely when there is none, so the
 * server answers exactly as before (and runs its retention prune).
 */
const setupMock = vi.hoisted(() => ({ mode: 'server' as 'demo' | 'server' | 'tauri' }));
const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('#lib/banto/setup.js', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));

const params = {
	pagination: { offset: 200, limit: 200 },
	sort: [{ field: 'ts', direction: 'desc' as const }],
	filters: []
};
const answer = { rows: [], totalCount: 0, asOfId: 0 };

function initAuth() {
	initBanto({
		dataProvider: {} as DataProvider,
		authProvider: {
			login: async () => ({ success: true }),
			logout: async () => {},
			resolve: async () => ({
				status: 'none',
				checked: '0.0' as CredentialRevision,
				current: '0.0' as CredentialRevision
			}),
			credentialRevision: () => '0.0' as CredentialRevision,
			onCredentialChanged: () => () => {}
		},
		resources: []
	});
}

afterEach(() => {
	vi.unstubAllGlobals();
	invokeMock.mockReset();
});

describe('listAuditLog (Issue #248)', () => {
	it.each([
		['without a boundary', null, '/api/audit-log/list'],
		['with a boundary', 42, '/api/audit-log/list?asOfId=42']
	])('REST %s', async (_name, asOfId, path) => {
		setupMock.mode = 'server';
		initAuth();
		const fetchMock = vi.fn(async () => new Response(JSON.stringify(answer), { status: 200 }));
		vi.stubGlobal('fetch', fetchMock);
		const { listAuditLog } = await import('./auditLogAdmin');
		const controller = new AbortController();

		await expect(listAuditLog(params, asOfId, controller.signal)).resolves.toEqual(answer);

		const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe(path);
		expect(init.method).toBe('POST');
		expect(JSON.parse(init.body as string)).toEqual(params);
		expect(init.signal).toBe(controller.signal);
	});

	it.each([
		['without a boundary', null, { params }],
		['with a boundary', 42, { params, asOfId: 42 }]
	])('Tauri %s', async (_name, asOfId, args) => {
		setupMock.mode = 'tauri';
		invokeMock.mockResolvedValue(answer);
		const { listAuditLog } = await import('./auditLogAdmin');

		await expect(listAuditLog(params, asOfId)).resolves.toEqual(answer);
		expect(invokeMock).toHaveBeenCalledWith('audit_log_list', args);
	});
});

describe('demo mode: read-only sample audit log (Issue #712)', () => {
	const demoParams = (extra: Partial<ListParams> = {}): ListParams => ({ ...params, ...extra });

	it('pages the fixed sample rows newest first, without calling the network', async () => {
		setupMock.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		const { listAuditLog, isAuditLogAvailable } = await import('./auditLogAdmin');

		const first = await listAuditLog(demoParams({ pagination: { offset: 0, limit: 10 } }), null);
		expect(first.rows).toHaveLength(10);
		expect(first.totalCount).toBeGreaterThanOrEqual(30);
		expect(first.asOfId).toBe(first.totalCount);
		expect(first.rows[0].id).toBe(first.asOfId);
		expect(first.rows[0].ts >= first.rows[1].ts).toBe(true);

		const second = await listAuditLog(
			demoParams({ pagination: { offset: 10, limit: 10 } }),
			first.asOfId
		);
		expect(second.rows[0].id).toBe(first.rows[9].id - 1);

		expect(isAuditLogAvailable()).toBe(false);
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});

	it('honours filters and the snapshot boundary', async () => {
		setupMock.mode = 'demo';
		const { listAuditLog } = await import('./auditLogAdmin');
		const all = await listAuditLog(demoParams({ pagination: { offset: 0, limit: 500 } }), null);
		const logins = await listAuditLog(
			demoParams({
				pagination: { offset: 0, limit: 500 },
				filters: [{ field: 'action', op: 'eq', value: 'login' }]
			}),
			null
		);
		expect(logins.totalCount).toBeGreaterThan(0);
		expect(logins.totalCount).toBeLessThan(all.totalCount);
		expect(logins.rows.every((row) => row.action === 'login')).toBe(true);

		const bounded = await listAuditLog(demoParams({ pagination: { offset: 0, limit: 500 } }), 5);
		expect(bounded.totalCount).toBe(5);
		expect(bounded.asOfId).toBe(5);
	});

	it('narrows the sample by the LOCAL day, across the day boundary (#1346)', async () => {
		setupMock.mode = 'demo';
		vi.stubEnv('TZ', 'Asia/Tokyo');
		const { listAuditLog } = await import('./auditLogAdmin');
		const { parseStoredTimestamp } = await import('./dateTime');
		const day = await listAuditLog(
			demoParams({
				pagination: { offset: 0, limit: 500 },
				filters: [{ field: 'ts', op: 'between', value: ['2026-11-02', '2026-11-03'] }]
			})
		);
		const local = day.rows.map((row) => parseStoredTimestamp(row.ts) as Date);
		expect(local.length).toBeGreaterThan(0);
		expect(local.every((date) => date.getDate() === 2 && date.getMonth() === 10)).toBe(true);
		// Early local morning is the previous day in UTC: it must be in.
		expect(day.rows.some((row) => row.ts.startsWith('2026-11-01'))).toBe(true);
		vi.unstubAllEnvs();
	});

	it('reads the retention config, and refuses to change it', async () => {
		setupMock.mode = 'demo';
		const { getAuditConfig, setAuditConfig } = await import('./auditLogAdmin');
		const { demoModeMessage } = await import('./clientText');
		await expect(getAuditConfig()).resolves.toMatchObject({ retentionDays: expect.any(Number) });
		await expect(setAuditConfig({ retentionDays: 1, retentionRows: 1 })).rejects.toMatchObject({
			message: demoModeMessage()
		});
	});
});

function storedDayStart(year: number, month: number, day: number): string {
	return new Date(year, month - 1, day).toISOString().slice(0, 19).replace('T', ' ');
}

describe('exportAuditLog (Issue #1298)', () => {
	const query = {
		sort: params.sort,
		filters: [
			{ field: 'ts', op: 'between' as const, value: ['2026-12-01', '2026-12-20'] },
			{ field: 'actorUsername', op: 'contains' as const, value: 'sato' },
			{ field: 'action', op: 'eq' as const, value: 'login' }
		]
	};
	const overLimit = { rows: [], totalCount: 5001, limit: 5000 };
	// The `ts` days are sent as the UTC instants where those LOCAL days begin (#1346).
	const sent = {
		...query,
		filters: [
			{
				field: 'ts',
				op: 'between' as const,
				value: [storedDayStart(2026, 12, 1), storedDayStart(2026, 12, 20)]
			},
			...query.filters.slice(1)
		]
	};

	it('sends the list the same local days', async () => {
		setupMock.mode = 'server';
		initAuth();
		const fetchMock = vi.fn(async () => Response.json(answer));
		vi.stubGlobal('fetch', fetchMock);
		const { listAuditLog } = await import('./auditLogAdmin');
		const list = { ...query, pagination: params.pagination };
		await listAuditLog(list);
		expect(fetchMock).toHaveBeenCalledWith(
			'/api/audit-log/list',
			expect.objectContaining({
				body: JSON.stringify({ ...sent, pagination: params.pagination })
			})
		);
		// The caller's filters (the grid's state) keep the days.
		expect(list.filters[0].value).toEqual(['2026-12-01', '2026-12-20']);
	});

	it('POSTs all current filters and sort without a page or boundary, returning an over-limit count', async () => {
		setupMock.mode = 'server';
		initAuth();
		const fetchMock = vi.fn(async () => Response.json(overLimit));
		vi.stubGlobal('fetch', fetchMock);
		const { exportAuditLog } = await import('./auditLogAdmin');
		const { signal } = new AbortController();
		await expect(exportAuditLog(query, signal)).resolves.toEqual(overLimit);
		expect(fetchMock).toHaveBeenCalledWith(
			'/api/audit-log/export',
			expect.objectContaining({
				method: 'POST',
				body: JSON.stringify(sent),
				headers: expect.objectContaining({ 'X-Banto-Client': 'banto' }),
				signal
			})
		);
	});
	it('uses the dedicated Tauri command and preserves a denial', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockRejectedValue({ kind: 'forbidden', message: 'denied' });
		const { exportAuditLog } = await import('./auditLogAdmin');
		await expect(exportAuditLog(query)).rejects.toMatchObject({
			body: { kind: 'forbidden', message: 'denied' }
		});
		expect(invokeMock).toHaveBeenCalledWith('audit_log_export', { params: sent });
	});
	// [scaffold:audit-csv] begin
	it('does not send the snapshot to the ordinary desktop export command', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockResolvedValueOnce(null).mockResolvedValueOnce('/private/export.csv');
		const { exportAuditLog } = await import('./auditLogAdmin');
		const { saveAuditCsvFile } = await import('./csvFile');
		await expect(exportAuditLog(query)).resolves.toBeNull();
		await expect(saveAuditCsvFile('header', 'unused.csv')).resolves.toEqual({
			path: '/private/export.csv'
		});
		expect(invokeMock.mock.calls).toEqual([
			['audit_log_export', { params: sent }],
			['audit_log_save_csv', { content: 'header' }]
		]);
	});
	// [scaffold:audit-csv] end

	it('declines demo exports before any request', async () => {
		setupMock.mode = 'demo';
		const fetchMock = vi.fn();
		vi.stubGlobal('fetch', fetchMock);
		const { exportAuditLog } = await import('./auditLogAdmin');
		const { demoModeMessage } = await import('./clientText');
		await expect(exportAuditLog(query)).rejects.toMatchObject({ message: demoModeMessage() });
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});
});
