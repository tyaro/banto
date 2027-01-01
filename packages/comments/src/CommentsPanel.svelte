<script lang="ts">
	/**
	 * The comments of one record (`docs/design/record-comments-design.md` §4.5):
	 * a field for a new one, the list newest first, edit and delete on the rows
	 * the server allows, and "older" pages. Loading, empty and error states are
	 * the panel's own.
	 *
	 * Transport, strings and the delete question are given from outside
	 * (`client`, `messages`, `confirmDelete`): this file imports nothing but
	 * `svelte` (conventions §4, verify:architecture `package-bare-imports`).
	 * Focus, a change of record or client, and the answer of a question follow
	 * `@banto/attachments`' panel.
	 */
	import { onDestroy, tick, untrack } from 'svelte';
	import BodyField from './BodyField.svelte';
	import { MAX_COMMENT_CHARS, checkBody, normalizeBody } from './core/body';
	import { countText } from './core/count';
	import { conflictCurrent, errorKind, errorMessage } from './core/errors';
	import { deviceDateTime } from './core/format';
	import {
		applyLocal,
		mergeOlder,
		oldestId,
		putRow,
		readThrough,
		type LocalWrite
	} from './core/pages';
	import { defaultCommentsMessages, type CommentsMessages } from './messages';
	import type { CommentRow, CommentsClient } from './types';

	interface Props {
		client: CommentsClient;
		resource: string;
		resourceId: string;
		/** `false`: no field and no buttons on the rows. */
		canWrite: boolean;
		title?: string;
		/** i18n layer 1 (docs/conventions.md §13): overrides of the panel's strings. */
		messages?: Partial<CommentsMessages>;
		/**
		 * Asks before a delete; resolve `true` to delete. `message` is
		 * `messages.deleteConfirm(author, when)`. Default: `window.confirm(message)`.
		 */
		confirmDelete?: (message: string, row: CommentRow) => boolean | Promise<boolean>;
		/** Shows `createdAt`. Default: the device's format (`Intl.DateTimeFormat`). */
		formatDateTime?: (iso: string) => string;
		/** Default: the server's limit, 2000. */
		maxLength?: number;
		/**
		 * Any value; when it changes, the list is read again without a loading
		 * state. The app changes it when it is told that comments changed.
		 */
		revision?: unknown;
		/** Whether unsent text exists. Called when that changes, and with `false` when the panel goes. */
		ondirty?: (dirty: boolean) => void;
		/**
		 * Whether a text (a new comment or an edit) was sent and its answer is
		 * still out: leaving does not call it off. Called like `ondirty`.
		 */
		onbusy?: (busy: boolean) => void;
	}

	let {
		client,
		resource,
		resourceId,
		canWrite,
		title = 'コメント',
		messages = {},
		confirmDelete = (message: string) => window.confirm(message),
		formatDateTime = deviceDateTime,
		maxLength = MAX_COMMENT_CHARS,
		revision,
		ondirty,
		onbusy
	}: Props = $props();

	// A parent may swap `messages` later (locale switch), so merge reactively.
	const t = $derived({ ...defaultCommentsMessages, ...messages });
	const uid = $props.id();

	type Status = 'loading' | 'ready' | 'failed' | 'unavailable';
	/** How a read of the list ended. `stale`: the panel shows another record by now. */
	type ReadOutcome = 'ok' | 'unavailable' | 'failed' | 'stale';

	let rows = $state.raw<CommentRow[]>([]);
	let hasMore = $state(false);
	let status = $state<Status>('loading');
	let loadError = $state<string | null>(null);
	/** A later read failed: shown with the list, which stays. */
	let refreshError = $state<string | null>(null);
	/** Why a delete or an "older" did not happen. */
	let actionError = $state<string | null>(null);
	/** Read out, not shown. */
	let announcement = $state('');

	let draft = $state('');
	let draftAttempted = $state(false);
	let draftFailure = $state<string | null>(null);
	let sending = $state(false);

	interface Editing {
		session: number;
		id: number;
		author: string;
		when: string;
		text: string;
		/** The text the edit started from. */
		original: string;
		/** The version the user has seen: the one a save is sent with. */
		version: number;
		attempted: boolean;
		failure: string | null;
		saving: boolean;
		/** Escape was pressed once with changed text. */
		armed: boolean;
		/** The comment's text after a conflict. */
		current: string | null;
		/** The comment is not there (to this session): the text stays, a save is not possible. */
		gone: boolean;
	}
	let editing = $state<Editing | null>(null);
	let editSession = 0;

	let loadingOlder = $state(false);
	let deletingIds = $state<number[]>([]);
	/** Deletes from the question on, so that a comment is asked about once. */
	const askedIds = new Set<number>();

	let panel: HTMLElement | undefined = $state();
	let heading: HTMLElement | undefined = $state();
	let composer: HTMLElement | undefined = $state();
	let listArea: HTMLElement | undefined = $state();
	let composerField: BodyField | undefined = $state();
	let editorField: BodyField | undefined = $state();

	let destroyed = false;

	// Deriveds: a parent that passes the same values again must not have the
	// list read again, nor the text of the field dropped.
	const currentClient = $derived(client);
	const targetResource = $derived(resource);
	const targetResourceId = $derived(resourceId);
	const currentRevision = $derived(revision);

	/** Counts the records shown. */
	let recordToken = 0;
	let sendToken = 0;

	/** Whether the panel still shows the record (and uses the client) of this call. */
	function trackRecord(): () => boolean {
		const owner = { client: currentClient, resource, resourceId, token: recordToken };
		// The props are compared too: the effect that counts runs only after they changed.
		return () =>
			!destroyed &&
			recordToken === owner.token &&
			currentClient === owner.client &&
			resource === owner.resource &&
			resourceId === owner.resourceId;
	}

	function focusStable(): void {
		heading?.focus();
	}

	/**
	 * What matches `leaving` is about to go away: a focus inside it moves to
	 * the heading instead of being lost.
	 */
	function keepFocus(leaving: string): void {
		const focused = document.activeElement;
		if (focused && panel?.contains(focused) && focused.closest(leaving)) focusStable();
	}

	function focusLost(): boolean {
		const focused = document.activeElement;
		return !focused || focused === document.body || !focused.isConnected;
	}

	/**
	 * A dialog that asked gives the focus back to the button that opened it. When
	 * that button is gone by then, nothing has the focus.
	 */
	function recoverFocus(opener: Element): void {
		// After the dialog closed and had its turn.
		setTimeout(() => {
			if (destroyed || opener.isConnected) return;
			const focused = document.activeElement;
			if (!focused || focused === document.body || focused.closest('[inert]')) focusStable();
		});
	}

	// Before the DOM update that removes what only a writer has.
	$effect.pre(() => {
		if (!canWrite) untrack(() => keepFocus('.composer, .editor, .row-actions'));
	});

	function itemOf(id: number): HTMLElement | null {
		return listArea?.querySelector<HTMLElement>(`[data-comment-id="${id}"]`) ?? null;
	}

	/** Empty first, so that the same sentence is read out again. */
	async function say(text: string): Promise<void> {
		const sameRecord = trackRecord();
		announcement = '';
		await tick();
		if (sameRecord()) announcement = text;
	}

	// --- the list -----------------------------------------------------------

	// List reads run one after another, so that an earlier answer cannot
	// replace a later one. Writes do not wait for them: they change the list by
	// id and are noted in `overlay` for the read that is on its way.
	let queue: Promise<unknown> = Promise.resolve();
	/** The read that has not started yet: a request for another one joins it. */
	let queued: Promise<ReadOutcome> | null = null;
	let overlay: LocalWrite[] = [];
	/** Counts the reads from the top, when they start. */
	let readsStarted = 0;

	function commit(write: LocalWrite): void {
		overlay.push(write);
		rows = applyLocal(rows, [write]);
	}

	/**
	 * The answer of a create or an update. `since` is `readsStarted` from when
	 * the write was sent. A new comment is shown at once only when no read
	 * started since then. A list read that ends without it takes it away again,
	 * and it comes back when one more read has it: it may be deleted by now.
	 */
	function commitAnswer(type: 'create' | 'update', row: CommentRow, since: number): void {
		const known = rows.some((entry) => entry.id === row.id);
		const show = type === 'create' && since === readsStarted;
		commit({ type: 'put', row });
		if (show) rows = putRow(rows, row);
		else if (!known) void requestRefresh();
	}

	/** Replaces the list in one step. A focus on something that goes away is not lost. */
	function show(next: CommentRow[], more: boolean, nextStatus: Status): void {
		const focused = document.activeElement;
		const inList = !!focused && !!listArea?.contains(focused);
		const inEditor = inList && !!focused.closest('.editor');
		rows = next;
		hasMore = more;
		status = nextStatus;
		if (editing) {
			const there = next.some((row) => row.id === editing?.id);
			if (!there) {
				editing.gone = true;
				editing.current = null;
				// A list that cannot be read does not say that the comment was deleted.
				editing.failure = nextStatus === 'unavailable' ? t.editUnavailable() : t.editGone();
			} else if (editing.gone) {
				editing.gone = false;
				editing.failure = null;
			}
		}
		if (!inList) return;
		const sameRecord = trackRecord();
		void tick().then(() => {
			if (!sameRecord() || !focusLost()) return;
			// The editor moved out of its row with the text.
			if (inEditor && editing) editorField?.focus();
			else focusStable();
		});
	}

	async function refresh(sameRecord: () => boolean): Promise<ReadOutcome> {
		const owner = { client: currentClient, resource, resourceId };
		// With older pages on screen, as far down as they went - and to the
		// comment being edited, so that one further down is not taken for gone.
		const shown = status === 'ready' ? oldestId(rows) : undefined;
		const through = editing ? Math.min(editing.id, shown ?? editing.id) : shown;
		readsStarted++;
		overlay = [];
		try {
			const page = await readThrough(
				(before) => owner.client.list(owner.resource, owner.resourceId, before),
				through
			);
			if (!sameRecord()) return 'stale';
			const written = overlay.length > 0;
			show(applyLocal(page.rows, overlay), page.hasMore, 'ready');
			loadError = null;
			refreshError = null;
			// This read may be older than those writes, and what it says about
			// their rows was not used: one more read settles it.
			if (written) void requestRefresh();
			return 'ok';
		} catch (err) {
			if (!sameRecord()) return 'stale';
			if (errorKind(err) === 'unavailable') {
				// Not to be read any more: what is on screen goes too.
				show([], false, 'unavailable');
				loadError = null;
				refreshError = null;
				return 'unavailable';
			}
			const reason = errorMessage(err, t.unknownError);
			if (status === 'ready') {
				refreshError = t.refreshFailed(reason);
			} else {
				status = 'failed';
				loadError = reason;
			}
			return 'failed';
		}
	}

	/** A read of the list that starts after this call. */
	function requestRefresh(): Promise<ReadOutcome> {
		if (queued) return queued;
		const sameRecord = trackRecord();
		const run: Promise<ReadOutcome> = queue.then(() => {
			if (queued === run) queued = null;
			return sameRecord() ? refresh(sameRecord) : 'stale';
		});
		queued = run;
		queue = run.catch(() => undefined);
		return run;
	}

	function retry(): void {
		keepFocus('.retry');
		status = 'loading';
		loadError = null;
		void requestRefresh();
	}

	$effect(() => {
		// The only intended dependencies. The client too: another one may use
		// the same ids for other comments.
		void currentClient;
		void targetResource;
		void targetResourceId;
		untrack(() => void requestRefresh());
		return () => {
			// Nothing of the record before is kept: not its rows, not its text.
			keepFocus('.list-area');
			recordToken++;
			sendToken++;
			queue = Promise.resolve();
			queued = null;
			overlay = [];
			rows = [];
			hasMore = false;
			status = 'loading';
			loadError = null;
			refreshError = null;
			actionError = null;
			announcement = '';
			draft = '';
			draftAttempted = false;
			draftFailure = null;
			sending = false;
			editing = null;
			loadingOlder = false;
			deletingIds = [];
			askedIds.clear();
		};
	});

	let revisionSeen = false;
	$effect(() => {
		void currentRevision;
		// The first run is the mount, which reads the list itself.
		if (!revisionSeen) {
			revisionSeen = true;
			return;
		}
		untrack(() => void requestRefresh());
	});

	function loadOlder(): void {
		if (loadingOlder) return;
		loadingOlder = true;
		actionError = null;
		const sameRecord = trackRecord();
		const owner = { client: currentClient, resource, resourceId };
		const run = queue.then(async () => {
			if (!sameRecord()) return;
			try {
				const before = oldestId(rows);
				if (before === undefined || !hasMore) return;
				overlay = [];
				const page = await owner.client.list(owner.resource, owner.resourceId, before);
				if (!sameRecord()) return;
				const merged = mergeOlder(rows, applyLocal(page.rows, overlay));
				const button = listArea?.querySelector('.older');
				const onButton = !!button && document.activeElement === button;
				rows = merged.rows;
				// The page after "more" may be empty: then this was the end.
				hasMore = page.hasMore && page.rows.length > 0;
				loadingOlder = false;
				if (overlay.length > 0) void requestRefresh();
				void say(merged.added.length > 0 ? t.olderLoaded(merged.added.length) : t.noOlder());
				await tick();
				if (!sameRecord() || !(onButton || focusLost())) return;
				// To where reading goes on; the button may be gone.
				if (merged.added.length > 0) itemOf(merged.added[0].id)?.focus();
				else if (!hasMore) focusStable();
			} catch (err) {
				if (!sameRecord()) return;
				if (errorKind(err) === 'unavailable') void requestRefresh();
				else actionError = errorMessage(err, t.unknownError);
			} finally {
				if (sameRecord()) loadingOlder = false;
			}
		});
		queue = run.catch(() => undefined);
	}

	// --- a new comment ------------------------------------------------------

	/** The text of a refused write. A refusal to read or write has the list read again. */
	function writeFailure(err: unknown): string {
		if (errorKind(err) !== 'unavailable') return errorMessage(err, t.unknownError);
		void requestRefresh();
		return t.writeRefused();
	}

	async function submit(): Promise<void> {
		if (!canWrite || sending) return;
		const check = checkBody(draft, maxLength);
		draftAttempted = true;
		if (check.problem) return;
		const owner = { client: currentClient, resource, resourceId };
		const sameRecord = trackRecord();
		const token = ++sendToken;
		const sent = draft;
		const since = readsStarted;
		sending = true;
		draftFailure = null;
		try {
			const row = await owner.client.create(owner.resource, owner.resourceId, check.body);
			if (!sameRecord()) return;
			commitAnswer('create', row, since);
			// What was typed while it was on its way stays.
			draft = draft.startsWith(sent) ? draft.slice(sent.length) : draft;
			draftAttempted = false;
			if (composer?.contains(document.activeElement)) composerField?.focus();
			void say(t.posted());
		} catch (err) {
			if (sameRecord()) draftFailure = writeFailure(err);
		} finally {
			if (token === sendToken) sending = false;
		}
	}

	// --- edit ---------------------------------------------------------------

	async function beginEdit(row: CommentRow): Promise<void> {
		if (!canWrite || !row.canEdit || editing) return;
		actionError = null;
		editing = {
			session: ++editSession,
			id: row.id,
			author: authorOf(row),
			when: formatDateTime(row.createdAt),
			text: row.body,
			original: row.body,
			version: row.version,
			attempted: false,
			failure: null,
			saving: false,
			armed: false,
			current: null,
			gone: false
		};
		await tick();
		editorField?.focus();
	}

	/** Ends the edit; the focus goes back to the row's "edit" button. */
	async function closeEdit(): Promise<void> {
		const edit = editing;
		if (!edit) return;
		const inEditor = !!document.activeElement?.closest('.editor');
		const sameRecord = trackRecord();
		editing = null;
		await tick();
		if (!sameRecord() || !(inEditor || focusLost())) return;
		const item = itemOf(edit.id);
		(item?.querySelector<HTMLElement>('.edit-btn') ?? item ?? heading)?.focus();
	}

	/** Escape. Changed text is not dropped by one key: the first press only says so. */
	function escapeEdit(): void {
		const edit = editing;
		if (!edit || edit.saving) return;
		if (normalizeBody(edit.text) !== edit.original && !edit.armed) {
			edit.armed = true;
			void say(t.discardHint());
			return;
		}
		void closeEdit();
	}

	async function saveEdit(): Promise<void> {
		const edit = editing;
		if (!canWrite || !edit || edit.saving || edit.gone) return;
		const check = checkBody(edit.text, maxLength);
		edit.attempted = true;
		if (check.problem) return;
		// Nothing to save: sent, it would mark the comment as edited.
		if (check.body === (edit.current ?? edit.original)) {
			void closeEdit();
			return;
		}
		const { session, id, version } = edit;
		const owner = currentClient;
		const since = readsStarted;
		const sameRecord = trackRecord();
		/** The edit this save belongs to, while it is still the one on screen. */
		const mine = () => (sameRecord() && editing?.session === session ? editing : null);
		edit.saving = true;
		edit.failure = null;
		try {
			const row = await owner.update(id, check.body, version);
			if (!sameRecord()) return;
			commitAnswer('update', row, since);
			const now = mine();
			if (!now) return;
			now.original = row.body;
			now.version = row.version;
			now.current = null;
			now.attempted = false;
			// Saved, and gone since: what the editor says about that stays.
			if (now.gone) return;
			// Text typed while it was on its way: the edit goes on, from what was saved.
			if (normalizeBody(now.text) === check.body) await closeEdit();
			void say(t.saved());
		} catch (err) {
			let now = mine();
			if (!now) return;
			const kind = errorKind(err);
			if (kind === 'other') {
				now.failure = errorMessage(err, t.unknownError);
				return;
			}
			const current = conflictCurrent(err);
			if (current?.id === id) commit({ type: 'put', row: current });
			// The text stays; the list says what the comment is now.
			await requestRefresh();
			now = mine();
			if (!now || now.gone) return;
			const row = rows.find((entry) => entry.id === id);
			if (row && row.version !== version) {
				// The next save is sent with the version shown here, so that it
				// cannot replace a text the user has not seen.
				now.current = row.body;
				now.version = row.version;
			}
			now.failure = kind === 'conflict' ? t.editConflict() : t.writeRefused();
		} finally {
			const now = mine();
			if (now) now.saving = false;
		}
	}

	// --- delete -------------------------------------------------------------

	// Where a question may be answered for (conventions §8). A derived, so that
	// a parent which passes the same values again does not void it.
	const destination = $derived(JSON.stringify([resource, resourceId, canWrite]));
	/** A question asked before the destination changed is void, also when it changed back. */
	let destinationToken = 0;
	$effect(() => {
		void currentClient;
		void destination;
		return () => {
			destinationToken++;
		};
	});

	async function handleDelete(row: CommentRow): Promise<void> {
		if (askedIds.has(row.id)) return;
		askedIds.add(row.id);
		const owner = currentClient;
		const sameRecord = trackRecord();
		const asked = destinationToken;
		const focused = document.activeElement;
		const opener = focused && panel?.contains(focused) ? focused : null;
		try {
			const confirmed = await confirmDelete(
				t.deleteConfirm(authorOf(row), formatDateTime(row.createdAt)),
				row
			);
			if (opener) recoverFocus(opener);
			// The answer is for what was on screen when it was asked.
			if (!confirmed || asked !== destinationToken || !canWrite || !sameRecord()) return;
			const shown = rows.find((entry) => entry.id === row.id);
			if (!shown) return;
			if (shown.version !== row.version || !shown.canDelete) {
				// Another text than the one asked about: not deleted unseen.
				actionError = t.deleteConflict();
				return;
			}
			deletingIds = [...deletingIds, row.id];
			actionError = null;
			await owner.remove(row.id, row.version);
			if (!sameRecord()) return;
			await removeShown(row.id);
			void say(t.deleted());
		} catch (err) {
			if (!sameRecord()) return;
			const kind = errorKind(err);
			if (kind === 'other') {
				actionError = errorMessage(err, t.unknownError);
				return;
			}
			const current = conflictCurrent(err);
			if (current?.id === row.id) commit({ type: 'put', row: current });
			const outcome = await requestRefresh();
			if (!sameRecord() || outcome === 'unavailable') return;
			const still = rows.some((entry) => entry.id === row.id);
			if (!still) actionError = t.deleteGone();
			else actionError = kind === 'conflict' ? t.deleteConflict() : t.deleteRefused();
		} finally {
			if (sameRecord()) {
				askedIds.delete(row.id);
				deletingIds = deletingIds.filter((id) => id !== row.id);
			}
		}
	}

	/** Takes a deleted comment off the list; a focus in its row goes to the row next to it. */
	async function removeShown(id: number): Promise<void> {
		const item = itemOf(id);
		const inside = !!item && item.contains(document.activeElement);
		const neighbour = (item?.nextElementSibling ?? item?.previousElementSibling) as
			HTMLElement | null | undefined;
		const sameRecord = trackRecord();
		commit({ type: 'remove', id });
		// The rest is only reachable from the top again.
		if (rows.length === 0 && hasMore) void requestRefresh();
		await tick();
		if (!sameRecord() || !inside) return;
		if (neighbour?.isConnected) neighbour.focus();
		else focusStable();
	}

	// --- unsent text --------------------------------------------------------

	const dirty = $derived(
		canWrite &&
			(normalizeBody(draft) !== '' ||
				(editing !== null && normalizeBody(editing.text) !== editing.original))
	);
	let reported = false;
	$effect(() => {
		const now = dirty;
		if (now === reported) return;
		reported = now;
		untrack(() => ondirty?.(now));
	});

	const busy = $derived(sending || (editing?.saving ?? false));
	let reportedBusy = false;
	$effect(() => {
		const now = busy;
		if (now === reportedBusy) return;
		reportedBusy = now;
		untrack(() => onbusy?.(now));
	});

	onDestroy(() => {
		destroyed = true;
		if (reported) ondirty?.(false);
		if (reportedBusy) onbusy?.(false);
	});

	function authorOf(row: CommentRow): string {
		return row.authorName || row.authorUsername;
	}

	const shownRows = $derived(
		rows.map((row) => ({ row, author: authorOf(row), when: formatDateTime(row.createdAt) }))
	);
</script>

{#snippet editor(edit: Editing)}
	<div class="editor">
		<BodyField
			bind:this={editorField}
			bind:value={edit.text}
			label={t.editLabel(edit.author, edit.when)}
			{maxLength}
			{t}
			attempted={edit.attempted}
			failure={edit.failure}
			hint={edit.armed ? t.discardHint() : undefined}
			readonly={edit.gone}
			onsubmit={() => void saveEdit()}
			oncancel={escapeEdit}
			oninput={() => (edit.armed = false)}
		/>
		{#if edit.current !== null}
			<div class="current">
				<p class="current-label">{t.currentBody()}</p>
				<p class="body">{edit.current}</p>
			</div>
		{/if}
		<div class="actions">
			<!-- `aria-disabled`, not `disabled`: a save must not drop the focus. -->
			<button
				type="button"
				class="save-btn"
				aria-disabled={edit.saving || edit.gone}
				onclick={() => void saveEdit()}
			>
				{edit.saving ? t.saving() : t.save()}
			</button>
			<button
				type="button"
				class="cancel-btn"
				aria-disabled={edit.saving}
				onclick={() => {
					if (!edit.saving) void closeEdit();
				}}
			>
				{t.cancel()}
			</button>
		</div>
	</div>
{/snippet}

<section class="panel" bind:this={panel} aria-labelledby="{uid}-title">
	<header class="header">
		<h2 id="{uid}-title" bind:this={heading} tabindex="-1">{title}</h2>
		{#if status === 'ready'}
			<span class="count">{countText(rows.length, hasMore, t)}</span>
		{/if}
	</header>

	{#if canWrite}
		<div class="composer" bind:this={composer}>
			<BodyField
				bind:this={composerField}
				bind:value={draft}
				label={t.composerLabel()}
				{maxLength}
				{t}
				attempted={draftAttempted}
				failure={draftFailure}
				hint={t.submitHint()}
				onsubmit={() => void submit()}
			/>
			<div class="actions">
				<!-- `aria-disabled`, not `disabled`: a send must not drop the focus. -->
				<button type="button" class="submit" aria-disabled={sending} onclick={() => void submit()}>
					{sending ? t.submitting() : t.submit()}
				</button>
			</div>
		</div>
	{/if}

	<p class="announcement" aria-live="polite">{announcement}</p>
	{#if actionError}
		<p class="message message--error" role="alert">{actionError}</p>
	{/if}
	{#if refreshError}
		<p class="message message--error" role="alert">{refreshError}</p>
	{/if}

	<div class="list-area" bind:this={listArea}>
		{#if canWrite && editing && !rows.some((row) => row.id === editing?.id)}
			<!-- Its comment is gone: the text stays here to be copied. -->
			{@render editor(editing)}
		{/if}

		{#if status === 'loading'}
			<p class="message" role="status" aria-live="polite">{t.loading()}</p>
		{:else if status !== 'ready'}
			<div class="message message--error">
				<p role="alert">{status === 'unavailable' ? t.unavailable() : loadError}</p>
				<button type="button" class="retry" onclick={retry}>{t.retry()}</button>
			</div>
		{:else if rows.length === 0}
			<p class="message">{t.empty()}</p>
		{:else}
			<ul class="comment-list">
				{#each shownRows as { row, author, when } (row.id)}
					<li class="comment" data-comment-id={row.id} tabindex="-1">
						<div class="meta">
							<span class="author">{author}</span>
							<time datetime={row.createdAt}>{when}</time>
							{#if row.updatedAt}
								<span class="edited">{t.edited()}</span>
							{/if}
						</div>
						{#if canWrite && editing?.id === row.id}
							{@render editor(editing)}
						{:else}
							<p class="body">{row.body}</p>
							{#if canWrite && (row.canEdit || row.canDelete)}
								<div class="row-actions">
									{#if row.canEdit}
										<!-- One edit at a time. -->
										<button
											type="button"
											class="edit-btn"
											aria-label={t.actionLabel(t.edit(), author, when)}
											aria-disabled={editing !== null}
											onclick={() => void beginEdit(row)}
										>
											{t.edit()}
										</button>
									{/if}
									{#if row.canDelete}
										<button
											type="button"
											class="delete-btn"
											aria-label={t.actionLabel(t.remove(), author, when)}
											aria-disabled={deletingIds.includes(row.id)}
											onclick={() => void handleDelete(row)}
										>
											{t.remove()}
										</button>
									{/if}
								</div>
							{/if}
						{/if}
					</li>
				{/each}
			</ul>
			{#if hasMore}
				<button type="button" class="older" aria-disabled={loadingOlder} onclick={loadOlder}>
					{loadingOlder ? t.olderLoading() : t.older()}
				</button>
			{/if}
		{/if}
	</div>
</section>

<style>
	.panel {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		box-shadow: var(--banto-shadow-sm);
		padding: var(--banto-space-5);
		/* Standard preset: no-op (var(--banto-backdrop) is `none`); the glass
		   preset opts in by overriding it, same as the attachments panel. */
		backdrop-filter: var(--banto-backdrop, none);
	}

	.header {
		display: flex;
		align-items: baseline;
		gap: var(--banto-space-3);
	}

	h2 {
		margin: 0;
		font-size: var(--banto-font-size-md);
		font-weight: 600;
		color: var(--banto-text);
	}

	h2:focus-visible,
	.comment:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: 2px;
	}

	.count {
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.composer,
	.editor,
	.list-area {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		min-width: 0;
	}

	.list-area {
		gap: var(--banto-space-3);
	}

	.actions,
	.row-actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
	}

	.actions {
		justify-content: flex-end;
	}

	.announcement {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	button {
		height: var(--banto-control-height-sm);
		box-sizing: border-box;
		padding: 0 var(--banto-space-4);
		border: none;
		border-radius: var(--banto-radius-md);
		background: var(--banto-primary-solid);
		color: var(--banto-on-solid);
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		white-space: nowrap;
		cursor: pointer;
		transition: background var(--banto-duration-fast) var(--banto-ease-out);
	}

	button:hover:not([aria-disabled='true']) {
		background: var(--banto-primary-solid-hover);
	}

	button[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.edit-btn,
	.cancel-btn,
	.older,
	.retry {
		background: var(--banto-surface-hover);
		color: var(--banto-text);
	}

	.edit-btn:hover:not([aria-disabled='true']),
	.cancel-btn:hover:not([aria-disabled='true']),
	.older:hover:not([aria-disabled='true']),
	.retry:hover {
		background: var(--banto-surface-subtle);
	}

	.older {
		align-self: center;
	}

	.delete-btn {
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
	}

	.delete-btn:hover:not([aria-disabled='true']) {
		background: var(--banto-danger-solid);
		color: var(--banto-on-solid);
	}

	.message {
		margin: 0;
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		font-size: var(--banto-font-size-md);
		color: var(--banto-text-muted);
	}

	.message p {
		margin: 0;
	}

	.message--error {
		color: var(--banto-danger-tint-text);
	}

	.comment-list {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.comment {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		padding: var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		min-width: 0;
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--banto-space-2);
		font-size: var(--banto-font-size-xs);
		color: var(--banto-text-muted);
	}

	.author {
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		color: var(--banto-text);
		overflow-wrap: anywhere;
	}

	.body {
		margin: 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
		/* Line breaks as written; a long word must not widen the panel. */
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.current {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		padding: var(--banto-space-2);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface-subtle);
	}

	.current-label {
		margin: 0;
		font-size: var(--banto-font-size-xs);
		font-weight: 600;
		color: var(--banto-text-muted);
	}
</style>
