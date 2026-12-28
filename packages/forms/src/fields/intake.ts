/**
 * Pure helpers for files arriving by drag & drop and by paste. `@banto/attachments`
 * holds its own copy (`core/intake.ts`): the two packages do not import each
 * other (conventions §4).
 */

/** Whether the drag carries files (not a text selection, a link, ...). */
export function hasFiles(data: DataTransfer | null): data is DataTransfer {
	return !!data && Array.from(data.types).includes('Files');
}

/**
 * The dropped files, with folders set apart by name (a folder cannot be sent).
 * Must run inside the `drop` handler: the items are emptied right after it.
 */
export function droppedFiles(data: DataTransfer): { files: File[]; folders: string[] } {
	const items = Array.from(data.items ?? []).filter((item) => item.kind === 'file');
	if (items.length === 0) return { files: Array.from(data.files), folders: [] };
	const files: File[] = [];
	const folders: string[] = [];
	for (const item of items) {
		const entry = item.webkitGetAsEntry?.();
		if (entry?.isDirectory) {
			folders.push(entry.name);
			continue;
		}
		const file = item.getAsFile();
		if (file) files.push(file);
	}
	return { files, folders };
}

const EXTENSIONS: Record<string, string> = { 'image/jpeg': 'jpg', 'image/svg+xml': 'svg' };

function extensionOf(mime: string): string {
	return EXTENSIONS[mime] ?? (mime.slice('image/'.length).replace(/[^a-z0-9]/gi, '') || 'img');
}

/** `20261228-153045`, local time. */
function stamp(at: Date): string {
	const two = (n: number) => String(n).padStart(2, '0');
	return (
		`${at.getFullYear()}${two(at.getMonth() + 1)}${two(at.getDate())}` +
		`-${two(at.getHours())}${two(at.getMinutes())}${two(at.getSeconds())}`
	);
}

/**
 * The images of a paste (nothing else is taken). A screenshot is always called
 * `image.<ext>`, so it gets a name of its own; a named file keeps its name.
 */
export function pastedImages(data: DataTransfer | null, prefix: string, at = new Date()): File[] {
	const images = Array.from(data?.files ?? []).filter((file) => file.type.startsWith('image/'));
	const unnamed = (file: File) => file.name === '' || /^image\.[a-z0-9+]+$/i.test(file.name);
	const several = images.filter(unnamed).length > 1;
	let index = 0;
	return images.map((file) => {
		if (!unnamed(file)) return file;
		index += 1;
		const suffix = several ? `-${index}` : '';
		const name = `${prefix}-${stamp(at)}${suffix}.${extensionOf(file.type)}`;
		return new File([file], name, { type: file.type, lastModified: file.lastModified });
	});
}
