import type { AttachmentMeta, AttachmentsClient } from '../types';
import { errorMessage } from './errors';

/**
 * Result of one `AttachmentsClient.list()` call, as a discriminated union
 * rather than a thrown exception - lets `AttachmentsPanel` (and this
 * module's own tests, see `tests/list.test.ts`) branch on
 * loading/一覧/空/エラー without needing a component render harness (the
 * states themselves follow attachments-plan §3.7; the logic is extracted
 * into plain functions because the workspace has no
 * `@testing-library/svelte`).
 */
export type ListOutcome =
	{ status: 'ok'; items: AttachmentMeta[] } | { status: 'error'; message: string };

/** Loads one record's attachments, converting a thrown error into `{status: 'error'}`. */
export async function fetchAttachmentList(
	client: Pick<AttachmentsClient, 'list'>,
	resource: string,
	resourceId: string
): Promise<ListOutcome> {
	try {
		const items = await client.list(resource, resourceId);
		return { status: 'ok', items };
	} catch (err) {
		return { status: 'error', message: errorMessage(err) };
	}
}

/** Splits a list into thumbnail-eligible (images) vs. plain file rows (attachments-plan §3.7). */
export function partitionByThumbnail(
	items: AttachmentMeta[],
	previewSvg = false
): {
	withThumbnail: AttachmentMeta[];
	withoutThumbnail: AttachmentMeta[];
} {
	const withThumbnail: AttachmentMeta[] = [];
	const withoutThumbnail: AttachmentMeta[] = [];
	for (const item of items) {
		(item.hasThumbnail ||
		(previewSvg && item.mime === 'image/svg+xml' && item.sizeBytes <= 1024 * 1024)
			? withThumbnail
			: withoutThumbnail
		).push(item);
	}
	return { withThumbnail, withoutThumbnail };
}

/**
 * The newest matching attachment visible on this parent (#1297).
 * Use the ordinary guarded list on every call, so denial and absence are
 * indistinguishable and no database-wide hash index is exposed.
 */
export async function findAttachmentBySha256(
	client: Pick<AttachmentsClient, 'list'>,
	resource: string,
	resourceId: string,
	sha256: string
): Promise<AttachmentMeta | undefined> {
	if (!/^[a-fA-F0-9]{64}$/.test(sha256)) return undefined;
	const hash = sha256.toLowerCase();
	const items = await client.list(resource, resourceId);
	return items.find(
		(item) => item.resource === resource && item.resourceId === resourceId && item.sha256 === hash
	);
}
