/**
 * Adapts `attachmentsAdmin.ts`'s free functions into the `AttachmentsClient`
 * shape `@banto/attachments`'s `AttachmentsPanel` expects (spec
 * `docs/design/attachments-plan.md` §3.7-§3.8, M20 unit C). This is the one place
 * app code and the transport-agnostic UI package meet - the package itself
 * never imports `attachmentsAdmin.ts` (spec: "アプリ固有 import なし"), and
 * this file is intentionally thin: it just renames/regroups the exports
 * below into the interface's method names, with no extra logic of its own.
 *
 * `isAttachmentsAvailable()` is exported from `attachmentsAdmin.ts`
 * directly (not wrapped here) - callers check it before ever mounting
 * `AttachmentsPanel` (see `items/[id]/+page.svelte`), since a demo-mode
 * mount would have nothing but rejected promises to show.
 */
import type { AttachmentsClient } from '@banto/attachments';
import type { SessionGuardedUpload } from '#lib/resource/sessionUpload.js';
import {
	listAttachments,
	uploadAttachment,
	deleteAttachment,
	getThumbnailUrl,
	getAttachmentBlob,
	getDownloadUrl
} from './attachmentsAdmin';

export const attachmentsClient: AttachmentsClient & SessionGuardedUpload = {
	list: listAttachments,
	upload: (resource, resourceId, file, onProgress) =>
		uploadAttachment(resource, resourceId, file, { onProgress }),
	// #714 F2: what a resource form's `file` field sends through
	// (`lib/resource/sessionUpload.ts`) - the adapter asks `guard.canSend()`
	// right before the request leaves.
	uploadWhile: (resource, resourceId, file, guard) =>
		uploadAttachment(resource, resourceId, file, guard),
	remove: deleteAttachment,
	thumbnailUrl: getThumbnailUrl,
	svgPreviewUrl: async (meta) => {
		const body = await getAttachmentBlob(meta);
		if (body.size > 1024 * 1024) throw new RangeError();
		// Decode as an image (no script or external resources). A data URL
		// avoids even a temporary same-origin SVG document URL. Only the
		// static PNG is ever exposed to the DOM or the context menu.
		const image = new Image();
		image.src = await new Promise<string>((resolve, reject) => {
			const reader = new FileReader();
			reader.onload = () => resolve(String(reader.result));
			reader.onerror = () => reject(reader.error);
			reader.readAsDataURL(body.slice(0, body.size, 'image/svg+xml'));
		});
		await image.decode();
		const canvas = document.createElement('canvas');
		const scale = 256 / Math.max(1, image.naturalWidth, image.naturalHeight);
		canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
		canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
		const ctx = canvas.getContext('2d');
		if (!ctx) throw new Error();
		ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
		const png = await new Promise<Blob>((resolve, reject) => {
			canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error())), 'image/png');
		});
		return URL.createObjectURL(png);
	},
	downloadUrl: getDownloadUrl
};
