import { describe, expect, it } from 'vitest';
import {
	fetchAttachmentList,
	findAttachmentBySha256,
	partitionByThumbnail
} from '../src/core/list';
import type { AttachmentMeta } from '../src/types';

function meta(overrides: Partial<AttachmentMeta> = {}): AttachmentMeta {
	return {
		id: 1,
		resource: 'items',
		resourceId: '42',
		fileName: 'photo.jpg',
		mime: 'image/jpeg',
		sizeBytes: 1024,
		sha256: 'abc',
		hasThumbnail: true,
		createdAt: '2026-07-15T00:00:00Z',
		createdBy: 'admin',
		...overrides
	};
}

describe('fetchAttachmentList', () => {
	it('returns status "ok" with the resolved list (covers the populated-list branch)', async () => {
		const items = [meta({ id: 1 }), meta({ id: 2, hasThumbnail: false, fileName: 'notes.txt' })];
		const outcome = await fetchAttachmentList({ list: async () => items }, 'items', '42');
		expect(outcome).toEqual({ status: 'ok', items });
	});

	it('returns status "ok" with an empty array (covers the empty-state branch)', async () => {
		const outcome = await fetchAttachmentList({ list: async () => [] }, 'items', '42');
		expect(outcome).toEqual({ status: 'ok', items: [] });
	});

	it('converts a thrown error into status "error" with a display message (covers the error branch)', async () => {
		const outcome = await fetchAttachmentList(
			{
				list: async () => {
					throw new Error('サーバーに接続できません');
				}
			},
			'items',
			'42'
		);
		expect(outcome).toEqual({ status: 'error', message: 'サーバーに接続できません' });
	});

	it('passes resource/resourceId through to the client unchanged', async () => {
		let received: [string, string] | null = null;
		await fetchAttachmentList(
			{
				list: async (resource, resourceId) => {
					received = [resource, resourceId];
					return [];
				}
			},
			'items',
			'42'
		);
		expect(received).toEqual(['items', '42']);
	});
});

describe('partitionByThumbnail', () => {
	it('splits image (hasThumbnail) items from file-row items, preserving order within each group', () => {
		const a = meta({ id: 1, hasThumbnail: true });
		const b = meta({ id: 2, hasThumbnail: false });
		const c = meta({ id: 3, hasThumbnail: true });
		const { withThumbnail, withoutThumbnail } = partitionByThumbnail([a, b, c]);
		expect(withThumbnail).toEqual([a, c]);
		expect(withoutThumbnail).toEqual([b]);
	});

	it('returns empty arrays for an empty list', () => {
		expect(partitionByThumbnail([])).toEqual({ withThumbnail: [], withoutThumbnail: [] });
	});
});

describe('findAttachmentBySha256', () => {
	const hash = 'ab'.repeat(32);
	it('calls the guarded list for one parent and returns its newest matching metadata', async () => {
		const newest = meta({ id: 4, sha256: hash });
		const client = {
			async list(resource: string, id: string) {
				expect([resource, id]).toEqual(['items', '42']);
				return [
					meta({ id: 6, sha256: hash, resourceId: '43' }),
					meta({ id: 5 }),
					newest,
					meta({ sha256: hash })
				];
			}
		};
		expect(await findAttachmentBySha256(client, 'items', '42', hash.toUpperCase())).toBe(newest);
		expect(await findAttachmentBySha256(client, 'items', '42', 'abc')).toBeUndefined();
		expect(await findAttachmentBySha256(client, 'items', '42', 'cd'.repeat(32))).toBeUndefined();
	});

	it('does not cache matches after read access disappears', async () => {
		let canRead = true;
		const client = { list: async () => (canRead ? [meta({ sha256: hash })] : []) };
		expect(await findAttachmentBySha256(client, 'items', '42', hash)).toBeDefined();
		canRead = false;
		expect(await findAttachmentBySha256(client, 'items', '42', hash)).toBeUndefined();
	});
});

it('only requests bounded SVG previews from an opted-in client', () => {
	const small = meta({ mime: 'image/svg+xml', hasThumbnail: false, sizeBytes: 1024 });
	const large = { ...small, sizeBytes: 1024 * 1024 + 1 };
	expect(partitionByThumbnail([small]).withThumbnail).toEqual([]);
	expect(partitionByThumbnail([small, large], true)).toEqual({
		withThumbnail: [small],
		withoutThumbnail: [large]
	});
});
