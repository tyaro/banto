import { describe, expect, it, vi } from 'vitest';
import { createAttachmentPdf, type AttachmentPdfState } from './attachmentPdf';
import type { AttachmentMeta } from './attachmentsAdmin';

const meta = (id: number): AttachmentMeta =>
	({ id, fileName: `${id}.pdf`, mime: 'application/pdf' }) as AttachmentMeta;

function setup() {
	const reads: { resolve: (blob: Blob) => void; reject: (error: unknown) => void }[] = [];
	const session = { live: true };
	const seen: { state: AttachmentPdfState } = { state: { status: 'closed' } };
	const onEnded = vi.fn();
	const save = vi.fn();
	const pdf = createAttachmentPdf({
		read: () => new Promise((resolve, reject) => reads.push({ resolve, reject })),
		live: () => session.live,
		reason: (error) => (error as Error).message,
		onChange: (state) => (seen.state = state),
		onEnded,
		save
	});
	return { pdf, reads, session, seen, onEnded, save };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
const bytes = (text: string) => new Blob([text]);

describe('createAttachmentPdf', () => {
	it('reads the bytes and shows them', async () => {
		const { pdf, reads, seen } = setup();
		void pdf.open(meta(1));
		expect(seen.state.status).toBe('loading');
		reads[0].resolve(bytes('abc'));
		await settle();
		expect(seen.state).toMatchObject({ status: 'ready', item: { id: 1 }, unreadable: false });
		expect(seen.state.status === 'ready' && seen.state.data.byteLength).toBe(3);
	});

	it('drops the answer for a PDF that another one replaced', async () => {
		const { pdf, reads, seen } = setup();
		void pdf.open(meta(1));
		void pdf.open(meta(2));
		reads[1].resolve(bytes('second'));
		await settle();
		reads[0].resolve(bytes('first'));
		await settle();
		expect(seen.state).toMatchObject({ status: 'ready', item: { id: 2 } });
	});

	it('stays closed when the answer arrives after the close', async () => {
		const { pdf, reads, seen } = setup();
		void pdf.open(meta(1));
		pdf.close();
		reads[0].resolve(bytes('abc'));
		await settle();
		expect(seen.state.status).toBe('closed');
	});

	it.each(['answer', 'failure'])(
		'closes instead of using a late %s of another session',
		async (how) => {
			const { pdf, reads, session, seen, onEnded } = setup();
			void pdf.open(meta(1));
			session.live = false;
			if (how === 'answer') reads[0].resolve(bytes('abc'));
			else reads[0].reject(new Error('nope'));
			await settle();
			expect(seen.state.status).toBe('closed');
			expect(onEnded).toHaveBeenCalledOnce();
		}
	);

	it('shows why a read failed, and reads again on retry', async () => {
		const { pdf, reads, seen } = setup();
		void pdf.open(meta(1));
		reads[0].reject(new Error('forbidden'));
		await settle();
		expect(seen.state).toMatchObject({ status: 'failed', reason: 'forbidden' });
		pdf.retry();
		expect(seen.state.status).toBe('loading');
		reads[1].resolve(bytes('abc'));
		await settle();
		expect(seen.state.status).toBe('ready');
	});

	it('saves the bytes it read, only while the session is live', async () => {
		const { pdf, reads, session, save, seen, onEnded } = setup();
		void pdf.open(meta(1));
		const blob = bytes('broken');
		reads[0].resolve(blob);
		await settle();
		pdf.markUnreadable();
		expect(seen.state).toMatchObject({ status: 'ready', unreadable: true });
		pdf.download();
		expect(save).toHaveBeenCalledExactlyOnceWith(blob, '1.pdf');
		session.live = false;
		pdf.download();
		expect(save).toHaveBeenCalledOnce();
		expect(onEnded).toHaveBeenCalledOnce();
		expect(seen.state.status).toBe('closed');
	});
});
