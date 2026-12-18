/**
 * Hands the exported CSV of the audit log and message overrides to the
 * administrator, the way the list pages do (`ResourceListPage.svelte`'s
 * export): a LAN browser downloads it; the desktop app (WebView2 shows no
 * save dialog for a download) writes it into the app's `exports/` folder and
 * opens that folder, with the same command the items list uses.
 */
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
