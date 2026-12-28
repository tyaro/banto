/**
 * The state behind `AttachmentPdfDialog.svelte`: reads one attachment's bytes
 * and drops an answer that is no longer wanted. Each `open` and `close` starts
 * a new generation; an answer is used only while its generation is the current
 * one and the session it was asked in is still live (#714).
 */
import type { AttachmentMeta } from './attachmentsAdmin';

export type AttachmentPdfState =
	| { status: 'closed' }
	| { status: 'loading'; item: AttachmentMeta }
	| { status: 'failed'; item: AttachmentMeta; reason: string }
	| {
			status: 'ready';
			item: AttachmentMeta;
			blob: Blob;
			data: ArrayBuffer;
			/** The viewer could not open these bytes as a PDF. */
			unreadable: boolean;
	  };

export interface AttachmentPdfOptions {
	read: (item: AttachmentMeta) => Promise<Blob>;
	/** Whether the session this was made for is still the live one. */
	live: () => boolean;
	/** The text of a read that failed. */
	reason: (error: unknown) => string;
	onChange: (state: AttachmentPdfState) => void;
	/** The session ended while reading or before saving: the dialog closes. */
	onEnded: () => void;
	save: (blob: Blob, fileName: string) => void;
}

export function createAttachmentPdf(options: AttachmentPdfOptions) {
	let state: AttachmentPdfState = { status: 'closed' };
	let generation = 0;

	function set(next: AttachmentPdfState): void {
		state = next;
		options.onChange(next);
	}

	function close(): void {
		generation += 1;
		if (state.status !== 'closed') set({ status: 'closed' });
	}

	function end(): void {
		close();
		options.onEnded();
	}

	async function open(item: AttachmentMeta): Promise<void> {
		const run = ++generation;
		set({ status: 'loading', item });
		try {
			const blob = await options.read(item);
			if (run !== generation) return;
			if (!options.live()) return end();
			const data = await blob.arrayBuffer();
			if (run !== generation) return;
			if (!options.live()) return end();
			set({ status: 'ready', item, blob, data, unreadable: false });
		} catch (error) {
			if (run !== generation) return;
			if (!options.live()) return end();
			set({ status: 'failed', item, reason: options.reason(error) });
		}
	}

	return {
		open,
		close,
		retry(): void {
			if (state.status === 'failed') void open(state.item);
		},
		markUnreadable(): void {
			if (state.status === 'ready' && !state.unreadable) set({ ...state, unreadable: true });
		},
		/** Saves the bytes already read. */
		download(): void {
			if (state.status !== 'ready') return;
			if (!options.live()) return end();
			options.save(state.blob, state.item.fileName);
		}
	};
}

/** Saves `blob` as a file, the way the attachments panel saves a download. */
export function saveBlob(blob: Blob, fileName: string): void {
	const url = URL.createObjectURL(blob);
	const a = document.createElement('a');
	a.href = url;
	a.download = fileName;
	document.body.appendChild(a);
	a.click();
	a.remove();
	URL.revokeObjectURL(url);
}
