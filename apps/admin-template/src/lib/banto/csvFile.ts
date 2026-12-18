/**
 * Hands the exported CSV of message overrides to the
 * administrator, the way the list pages do (`ResourceListPage.svelte`'s
 * export): a LAN browser downloads it; the desktop app (WebView2 shows no
 * save dialog for a download) writes it into the app's `exports/` folder and
 * opens that folder, with the same command the items list uses.
 */
import { invokeCommand } from './adminTransport';
import { exportCsvToFolder } from '#lib/banto/itemsAdmin.js';
import { getBantoMode } from '#lib/banto/setup.js';

/** Where the file went: `path` is set on the desktop app only. */
export interface SavedCsvFile {
	path: string | null;
}

function downloadTextFile(content: string, filename: string, mimeType: string): void {
	const url = URL.createObjectURL(new Blob([content], { type: mimeType }));
	try {
		const a = document.createElement('a');
		a.href = url;
		a.download = filename;
		document.body.appendChild(a);
		a.click();
		document.body.removeChild(a);
	} finally {
		URL.revokeObjectURL(url);
	}
}

export async function saveCsvFile(csv: string, filename: string): Promise<SavedCsvFile> {
	if (getBantoMode() === 'tauri') {
		const { path } = await exportCsvToFolder(csv, filename);
		return { path };
	}
	downloadTextFile(csv, filename, 'text/csv;charset=utf-8');
	return { path: null };
}

/** Audit snapshots never enter the ordinary desktop exports directory. */
export async function saveAuditCsvFile(csv: string, filename: string): Promise<SavedCsvFile> {
	if (getBantoMode() === 'tauri') {
		const path = await invokeCommand<string>('audit_log_save_csv', { content: csv });
		return { path };
	}
	downloadTextFile(csv, filename, 'text/csv;charset=utf-8');
	return { path: null };
}
