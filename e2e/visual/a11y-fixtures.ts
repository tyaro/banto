/**
 * The ways of running a11y.spec.ts needs for the screens the browser demo cannot open (Issue
 * #1343): a LAN browser of a stubbed server (データ管理・画面の文言・表示言語の管理) and the
 * stubbed desktop app (セキュリティ, the same IPC stub as the desktop settings specs). Only the
 * endpoints those screens read are answered; each stored value is there so that the scan sees
 * filled lists and fields, not empty states.
 */
import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { catalogFingerprint } from '../../apps/admin-template/vite/messageOverrides';
import { installSettingsLayoutStub, serveOnTauriOrigin } from '../tests/tauri-settings-fixture';

const en = JSON.parse(
	readFileSync(new URL('../../apps/admin-template/messages/en.json', import.meta.url), 'utf8')
) as Record<string, string>;

const stored = (locale: string, key: string, text: string) => ({
	locale,
	key,
	text,
	sourceText: en[key],
	standardText: en[key],
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'Admin',
	revision: `rev-${locale}-${key}`
});

/** Call after `primeTheme`, before the first `page.goto()`: a LAN browser signed in as an administrator. */
export async function serveStubbedServer(page: Page): Promise<void> {
	await page.addInitScript(() => {
		localStorage.setItem('banto.locale', 'ja');
		sessionStorage.setItem('banto.auth.token', 'stubbed');
	});
	const rows = [stored('ja', 'nav.settings', '環境設定'), stored('fr', 'nav.settings', 'Réglages')];
	const replies: Record<string, unknown> = {
		'/api/auth/check': { ok: true },
		'/api/auth/identity': { id: '1', name: 'Admin', role: 'admin' },
		'/api/auth/status': { grants: {} },
		'/api/login-notice': { notice: '' },
		'/api/system/info': { dbDialect: 'sqlite' },
		'/api/audit-log/config': { retentionDays: 90, retentionRows: 100_000 },
		// [scaffold:trash-screen] begin
		'/api/trash/resources': { resources: ['items'] },
		'/api/trash/list': {
			rows: [
				{
					id: 1,
					resource: 'items',
					resourceId: '12',
					title: '消した商品',
					deletedAt: '2026-12-16T00:00:00Z',
					deletedBy: 'Admin',
					purgeAfter: '2027-01-15T00:00:00Z'
				}
			],
			totalCount: 1
		},
		// [scaffold:trash-screen] end
		'/api/backups': [
			{
				fileName: 'banto-20261216-000000.sqlite3',
				sizeBytes: 204_800,
				createdAt: '2026-12-16 00:00:00',
				attachmentCount: 3
			}
		],
		'/api/backups/pending-restore': null,
		'/api/backups/config': { keepCount: null, reminderDays: 7 },
		'/api/backups/status': {
			available: true,
			historyUnavailable: false,
			lastBackupAt: '2026-12-16 00:00:00',
			elapsedDays: 12,
			reminderDays: 7,
			due: true
		},
		'/api/message-overrides': {
			fingerprint: catalogFingerprint(en),
			overrides: { ja: { 'nav.settings': '環境設定' } },
			languages: []
		},
		'/api/message-overrides/rows': {
			fingerprint: catalogFingerprint(en),
			rows,
			textsRevisions: { ja: 'rev-ja', fr: 'rev-fr' }
		},
		'/api/message-overrides/languages': {
			languages: [
				{
					code: 'fr',
					name: 'Français',
					fallbackLocale: 'en',
					published: false,
					revision: 'rev-fr-0',
					updatedBy: 'Admin',
					updatedAt: '2026-12-16 00:00:00',
					translated: 1,
					translatable: 100
				}
			]
		}
	};
	await page.route(/\/api\//, async (route) => {
		const path = new URL(route.request().url()).pathname;
		// The event stream stays open (left pending), or the connection banner is scanned too.
		if (path === '/api/events') return;
		return path in replies
			? route.fulfill({ json: replies[path] })
			: route.fulfill({ status: 404, json: { kind: 'not_found', message: 'Not stubbed' } });
	});
}

/** Call after `primeTheme`, before the first `page.goto()`: the desktop app, opened with `tauriUrl(path)`. */
export async function serveStubbedDesktop(page: Page, baseURL: string | undefined): Promise<void> {
	await serveOnTauriOrigin(page, baseURL);
	await installSettingsLayoutStub(page);
}
