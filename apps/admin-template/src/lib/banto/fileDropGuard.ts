/**
 * A file dropped where nothing takes it would make the browser open it in place
 * of the page, losing what was typed. Put on `window` (`dragover` and `drop`):
 * a drop target runs first and marks the event handled. A file input keeps the
 * browser's own drop. In the desktop app this goes with `dragDropEnabled: false`
 * (tauri.conf.json), without which the webview gets no HTML5 drop events.
 */
export function refuseStrayFileDrop(event: DragEvent): void {
	const data = event.dataTransfer;
	if (event.defaultPrevented || !data || !Array.from(data.types).includes('Files')) return;
	const input = event.target as Partial<HTMLInputElement> | null;
	if (input?.tagName === 'INPUT' && input.type === 'file' && !input.disabled) return;
	event.preventDefault();
	data.dropEffect = 'none';
}
