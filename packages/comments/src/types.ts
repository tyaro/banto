/**
 * Public types of `@banto/comments` (`docs/design/record-comments-design.md`
 * §4.3, §4.5). Written here, not imported from the app: the package stays
 * transport-agnostic, so these shapes are the contract the app's client has
 * to match.
 */

/**
 * One comment as the server answers it: `banto_comments::Comment` plus what
 * this session may do with it (`CommentView`, camelCase on the wire).
 */
export interface CommentRow {
	id: number;
	resource: string;
	resourceId: string;
	body: string;
	authorUsername: string;
	/** Display name as it was when the comment was written. */
	authorName: string;
	/** ISO 8601, UTC. */
	createdAt: string;
	/** `null` until the comment is edited. */
	updatedAt: string | null;
	version: number;
	canEdit: boolean;
	canDelete: boolean;
}

/** One page, newest first. */
export interface CommentPage {
	rows: CommentRow[];
	/** Older comments existed at this read: ask again with the last row's id as `before`. */
	hasMore: boolean;
}

/**
 * The transport `CommentsPanel` is given. Rejections are read by shape (see
 * `core/errors.ts`): `{ body: { kind } }` as `@banto/admin-core`'s
 * `ProviderError` has it, or anything with a `message`.
 */
export interface CommentsClient {
	/** The newest page, or the page older than the comment `before`. That page may be empty. */
	list(resource: string, resourceId: string, before?: number): Promise<CommentPage>;
	create(resource: string, resourceId: string, body: string): Promise<CommentRow>;
	/** Rejects with `kind: 'conflict'` when `version` is not the current one. */
	update(id: number, body: string, version: number): Promise<CommentRow>;
	/** Rejects with `kind: 'conflict'` when `version` is not the current one. */
	remove(id: number, version: number): Promise<void>;
}
