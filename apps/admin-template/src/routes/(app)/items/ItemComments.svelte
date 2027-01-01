<!--
	The comments of one item (docs/design/record-comments-design.md §4.5,
	deletable per docs/template-scope.md §3), rendered in `ResourceDetail`'s
	`after` below the attachments - by the detail page (`[id]/+page.svelte`)
	and by the list's drawer (`+page.svelte`).

	Not mounted in demo mode (no server) nor for a viewer-public session (the
	server shows it no comments, §3 K11). What the server answers decides
	everything else: `canWrite` only hides the field and the buttons.

	The scaffold's comments remover deletes this file and the marked places
	that use it.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { CommentsPanel, type CommentsClient } from '@banto/comments';
	import { currentSessionScope, isCurrentSessionScope } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { commentsClient, followComments, isCommentsAvailable } from '#lib/banto/commentsAdmin.js';
	import { commentsMessages } from '#lib/banto/commentsMessages.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import type { SetAfterUnsaved } from '#lib/resource/afterUnsaved.svelte.js';
	import { whileLive } from '#lib/resource/sessionUpload.js';
	import { sessionStore } from '#lib/session.svelte.js';

	interface Props {
		id: number;
		/** The record can be edited by this session: who may write (§4.2). */
		canWrite: boolean;
		/** `ResourceDetail`'s: a comment being written makes leaving the record ask first. */
		setUnsaved: SetAfterUnsaved;
	}

	let { id, canWrite, setUnsaved }: Props = $props();

	/** The parent resource (`COMMENT_PARENTS` of `core/src/comment_wiring.rs` has it). */
	const RESOURCE = 'items';

	// Nothing goes out once the session this panel was mounted for has ended
	// (logout, or another user logging in, while a text is still on screen).
	const scope = currentSessionScope();
	const live = () => isCurrentSessionScope(scope);
	const refused = () => m['connection.saveFailed']();
	const client: CommentsClient = {
		list: whileLive(commentsClient.list, live, refused),
		create: whileLive(commentsClient.create, live, refused),
		update: whileLive(commentsClient.update, live, refused),
		remove: whileLive(commentsClient.remove, live, refused)
	};

	// K10: the panel reads again when comments changed anywhere, when items
	// did (this one may be in the trash now) and after a reconnect. Reading
	// writes nothing, so this session's own comment costs one more read, no more.
	let changes = $state(0);
	onDestroy(followComments(RESOURCE, () => (changes += 1)));
	// A change of what this session may do reads again too: `canEdit` /
	// `canDelete` of the rows on screen are the server's answer for the old role.
	// An admin made an editor still writes, but deletes only its own.
	const revision = $derived(
		[changes, canWrite, sessionStore.role, ...sessionStore.permissions].join(':')
	);

	const SOURCE = 'comments';
	// Plain variables: only the callbacks below read them.
	let unsent = false;
	let sending = false;
	const report = () => setUnsaved(SOURCE, unsent, sending);
	// The panel says `false` itself when it goes away; this covers a panel that never was mounted.
	onDestroy(() => setUnsaved(SOURCE, false));
</script>

{#if isCommentsAvailable() && !sessionStore.publicViewer}
	<CommentsPanel
		{client}
		resource={RESOURCE}
		resourceId={String(id)}
		title={m['comments.title']()}
		messages={commentsMessages()}
		{canWrite}
		{revision}
		formatDateTime={formatStoredDateTime}
		ondirty={(dirty) => {
			unsent = dirty;
			report();
		}}
		onbusy={(busy) => {
			sending = busy;
			report();
		}}
		confirmDelete={(message) =>
			confirmAction({
				title: m['common.deleteConfirmTitle'](),
				message,
				confirmLabel: m['common.delete'](),
				danger: true
			})}
	/>
{/if}
