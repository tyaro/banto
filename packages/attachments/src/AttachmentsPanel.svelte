<script lang="ts">
	/**
	 * Attachment panel for one resource record (spec `docs/design/attachments-plan.md`
	 * §3.7): thumbnail grid for images, a file-row list for everything else,
	 * upload (`canWrite` only: the picker, a drop on the panel or a pasted image;
	 * several files are sent one after another), and delete (`canWrite` only, confirmed).
	 * Loading/empty/error states are owned entirely inside this component
	 * (existing ownership-boundary rule already followed by
	 * `@banto/grid-svelte`'s internal empty/error states) - the host page
	 * never has to branch on attachment-loading state itself.
	 *
	 * Transport is fully injected via `client: AttachmentsClient` - this file
	 * has no app-specific import (no `sessionStore`, no `@banto/admin-core`
	 * `ProviderError`; see `core/errors.ts`). The app wires a concrete
	 * client from `attachmentsAdmin.ts`.
	 *
	 * The delete confirmation is injected the same way (`confirmDelete`): an
	 * app with an in-page dialog (admin-template: `@banto/ui`'s ConfirmDialog,
	 * Issue #556) passes it in, since this package imports nothing but `svelte`
	 * (conventions §4, verify:architecture `package-bare-imports`). Omitted =
	 * `window.confirm`, today's behaviour.
	 */
	import { onDestroy, untrack } from 'svelte';
	import type { AttachmentMeta, AttachmentsClient } from './types';
	import { formatFileSize } from './core/format';
	import { fileTypeLabel } from './core/fileType';
	import { errorMessage } from './core/errors';
	import { fetchAttachmentList, partitionByThumbnail } from './core/list';
	import { droppedFiles, hasFiles, pastedImages } from './core/intake';
	import UploadProgress from './UploadProgress.svelte';
	import { defaultAttachmentsMessages, type AttachmentsMessages } from './messages';

	interface Props {
		client: AttachmentsClient;
		resource: string;
		resourceId: string;
		canWrite: boolean;
		title?: string;
		/** i18n layer 1 (docs/conventions.md §13): overrides for this component's visible strings. Defaults reproduce today's Japanese output. */
		messages?: Partial<AttachmentsMessages>;
		/**
		 * Asks before a delete; resolve `true` to delete. `message` is
		 * `messages.deleteConfirm(item.fileName)`. Default: `window.confirm(message)`.
		 */
		confirmDelete?: (message: string, item: AttachmentMeta) => boolean | Promise<boolean>;
		/**
		 * Asked right before a download is saved (after `client.downloadUrl`
		 * resolved). Return `false` (for example, the session the panel was
		 * mounted for has ended) and nothing is saved; the object URL is freed.
		 * Default: always saves.
		 */
		canSave?: () => boolean;
		/**
		 * With `onOpen`: a row in the file list for which this returns `true` gets
		 * an "open" button. What "open" does is the app's. Items shown as
		 * thumbnails are not asked.
		 */
		canOpen?: (item: AttachmentMeta) => boolean;
		/** The "open" button of `canOpen`'s rows was pressed. */
		onOpen?: (item: AttachmentMeta) => void;
	}

	let {
		client,
		resource,
		resourceId,
		canWrite,
		title = '添付ファイル',
		messages = {},
		confirmDelete = (message: string) => window.confirm(message),
		canSave = () => true,
		canOpen,
		onOpen
	}: Props = $props();

	// i18n layer 1: `messages` is an override bundle, but a parent may swap it
	// later (locale switch), so merge reactively.
	const t = $derived({ ...defaultAttachmentsMessages, ...messages });

	let items = $state<AttachmentMeta[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	/** Object URLs for `hasThumbnail` items that resolved successfully - keyed by attachment id. Caller (this component) owns revoking every entry (attachments-plan §3.7). */
	let thumbnails = $state<Map<number, string>>(new Map());

	/** The batch being sent (`null`: none). */
	let progress = $state<{ current: number; total: number } | null>(null);
	/** The file on its way. `shown`: it has taken long enough to show its progress. */
	let sending = $state<{
		name: string;
		bytes: { sent: number; total: number } | null;
		shown: boolean;
	} | null>(null);
	/** Shows the progress of the file on its way once `PROGRESS_DELAY_MS` passed. */
	let revealTimer: ReturnType<typeof setTimeout> | undefined;
	/** Reads out the start of the batch. Per batch, not per file: many quick files are a long wait too. */
	let announceTimer: ReturnType<typeof setTimeout> | undefined;
	const PROGRESS_DELAY_MS = 500;
	/** The files of the last batch that were not uploaded. */
	let failures = $state<{ name: string; reason: string }[]>([]);
	/** Read out, not shown: a slow batch is on its way, files arrived. Failures are alerts of their own. */
	let announcement = $state('');
	let dragging = $state(false);
	// Lists, not one id: several files can be on their way at once.
	let deletingIds = $state<number[]>([]);
	let downloadingIds = $state<number[]>([]);
	/** Deletes from the question on, so that a file is asked about once. Not shown, hence not state. */
	const askedIds = new Set<number>();
	/** Surfaced separately from `error` so a failed delete/download doesn't blank out the currently-rendered list. */
	let actionError = $state<string | null>(null);

	let fileInput: HTMLInputElement | undefined = $state();
	let uploadButton: HTMLButtonElement | undefined = $state();
	let panel: HTMLElement | undefined = $state();
	let heading: HTMLElement | undefined = $state();

	const uploading = $derived(progress !== null);
	// Drop and paste send at once, so they wait for a list that is known.
	const accepting = $derived(canWrite && !uploading && !loading && error === null);
	const hintId = $props.id();

	const grouped = $derived(partitionByThumbnail(items, !!client.svgPreviewUrl));

	// Bumped on every reload() and on effect teardown; lets an in-flight
	// request that got superseded (resource/resourceId changed, or a second
	// reload was triggered before the first settled) detect it should
	// discard its result instead of clobbering newer state - and, for
	// thumbnails specifically, revoke the object URLs it fetched but never
	// displayed.
	let loadToken = 0;

	function clearThumbnails(): void {
		for (const url of thumbnails.values()) URL.revokeObjectURL(url);
		thumbnails = new Map();
	}

	async function loadThumbnails(list: AttachmentMeta[], token: number): Promise<void> {
		const targets = partitionByThumbnail(list, !!client.svgPreviewUrl).withThumbnail;
		if (targets.length === 0) return;
		const resolved = await Promise.all(
			targets.map(async (item) => {
				try {
					const url = await (item.mime === 'image/svg+xml' && client.svgPreviewUrl
						? client.svgPreviewUrl(item)
						: client.thumbnailUrl(item));
					return [item.id, url] as const;
				} catch {
					// One bad thumbnail (e.g. a stale backup restore, attachments-plan §8's
					// known limitation) shouldn't break the rest of the grid - it
					// just falls back to the type-badge tile below.
					return null;
				}
			})
		);
		if (token !== loadToken) {
			for (const entry of resolved) if (entry) URL.revokeObjectURL(entry[1]);
			return;
		}
		const map = new Map<number, string>();
		for (const entry of resolved) if (entry) map.set(entry[0], entry[1]);
		thumbnails = map;
	}

	/**
	 * What matches `leaving` is about to go away: a focus inside it moves to the
	 * upload button, or to the heading when there is none, instead of being lost.
	 */
	function keepFocus(leaving: string): void {
		const focused = document.activeElement;
		if (focused && panel?.contains(focused) && focused.closest(leaving)) {
			focusStable();
		}
	}

	function focusStable(): void {
		(canWrite ? uploadButton : heading)?.focus();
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

	// Before the DOM update that removes the buttons of a writer.
	$effect.pre(() => {
		if (!canWrite) untrack(() => keepFocus('.upload, .delete-btn'));
	});

	async function reload(targetResource: string, targetResourceId: string): Promise<void> {
		const token = ++loadToken;
		// The list, or the retry button of a failed one.
		keepFocus('.thumb-grid, .file-list, .retry');
		loading = true;
		error = null;
		actionError = null;
		clearThumbnails();

		const outcome = await fetchAttachmentList(client, targetResource, targetResourceId);
		if (token !== loadToken) return;

		if (outcome.status === 'ok') {
			items = outcome.items;
			loading = false;
			await loadThumbnails(outcome.items, token);
		} else {
			items = [];
			error = outcome.message;
			loading = false;
		}
	}

	function retry(): void {
		void reload(resource, resourceId);
	}

	// Deriveds: a parent that passes the same record again (e.g. because only
	// `canWrite` changed) must not have the list read again.
	const currentClient = $derived(client);
	const targetResource = $derived(resource);
	const targetResourceId = $derived(resourceId);

	/** Counts the lists shown: what is marked busy belongs to one of them. */
	let listToken = 0;

	$effect(() => {
		// Re-run on mount and whenever client/resource/resourceId change (attachments-plan §3.7).
		// These three reads are the effect's ONLY intended dependencies. The client too:
		// another one may use the same ids for other files.
		void currentClient;
		const record = [targetResource, targetResourceId] as const;
		// untrack: reload()'s synchronous prefix (everything before its first
		// await) otherwise runs inside this effect's tracking context, and
		// clearThumbnails() both READS `thumbnails` (registering it as a
		// dependency) and WRITES it - the effect would then re-trigger itself
		// forever (effect_update_depth_exceeded, hammering list requests;
		// caught by smoke scenario 8, which lingers on the panel where the
		// pre-existing scenarios navigated away too fast to crash).
		untrack(() => void reload(...record));
		return () => {
			loadToken++;
			clearThumbnails();
			listToken++;
			askedIds.clear();
			deletingIds = [];
			downloadingIds = [];
		};
	});

	// Where the files go (conventions §8). Deriveds, so that a parent which
	// passes the same values again does not count as a change of destination.
	const destination = $derived(JSON.stringify([resource, resourceId, canWrite]));
	let batchToken = 0;
	/** A question asked before the destination changed is void, also when it changed back. */
	let destinationToken = 0;
	let destroyed = false;
	onDestroy(() => {
		destroyed = true;
	});

	// Another destination (or no right to write): the rest of the batch is not
	// sent, and the screen forgets about it.
	$effect(() => {
		void currentClient;
		void destination;
		return () => {
			destinationToken++;
			batchToken++;
			progress = null;
			clearTimeout(revealTimer);
			clearTimeout(announceTimer);
			sending = null;
			failures = [];
			announcement = '';
			dragging = false;
		};
	});

	/** Whether the panel still shows the record (and uses the client) of this call. */
	function trackRecord(): () => boolean {
		const owner = { client: currentClient, resource, resourceId };
		return () =>
			!destroyed &&
			currentClient === owner.client &&
			resource === owner.resource &&
			resourceId === owner.resourceId;
	}

	async function addFiles(files: File[], folders: string[] = []): Promise<void> {
		if (!canWrite || progress !== null || files.length + folders.length === 0) return;
		failures = folders.map((name) => ({ name, reason: t.folderRefused() }));
		announcement = '';
		if (files.length === 0) return;

		const owner = { client: currentClient, resource, resourceId };
		const token = ++batchToken;
		// The props are compared too: the effect above runs only after they changed.
		const sameRecord = trackRecord();
		const mine = () => token === batchToken && sameRecord();
		let sent = 0;
		const startTimer = setTimeout(() => {
			if (mine()) announcement = t.uploading();
		}, PROGRESS_DELAY_MS);
		announceTimer = startTimer;
		try {
			for (const [index, file] of files.entries()) {
				if (!mine() || !canWrite) break;
				progress = { current: index + 1, total: files.length };
				// The next file shows its progress at once if the one before it did.
				const shown = sending?.shown ?? false;
				sending = { name: file.name, bytes: null, shown };
				const timer = shown
					? undefined
					: setTimeout(() => {
							if (mine() && sending) sending.shown = true;
						}, PROGRESS_DELAY_MS);
				revealTimer = timer;
				// A client may report after its upload settled, or after the
				// destination changed: ignored.
				let open = true;
				try {
					await owner.client.upload(owner.resource, owner.resourceId, file, (done, size) => {
						if (open && mine() && sending && size > 0) {
							sending.bytes = { sent: done, total: size };
						}
					});
					sent++;
				} catch (err) {
					if (!mine()) continue;
					const reason = errorMessage(err, { unknown: t.unknownError });
					failures = [...failures, { name: file.name, reason }];
				} finally {
					open = false;
					clearTimeout(timer);
				}
			}
			clearTimeout(startTimer);
			if (token === batchToken) sending = null;
			// What arrived belongs to the record, also when the batch was cut short.
			if (sent > 0 && sameRecord()) await reload(owner.resource, owner.resourceId);
		} finally {
			clearTimeout(startTimer);
			if (token === batchToken) {
				announcement = sent > 0 ? t.uploaded(sent) : '';
				progress = null;
				sending = null;
			}
		}
	}

	function handleDragOver(event: DragEvent): void {
		const data = event.dataTransfer;
		if (!hasFiles(data)) return;
		// Also when nothing is accepted: the browser must not open the file.
		event.preventDefault();
		data.dropEffect = accepting ? 'copy' : 'none';
		dragging = true;
	}

	function handleDragLeave(event: DragEvent & { currentTarget: HTMLElement }): void {
		// Moving between the panel's own children is not leaving.
		if (!event.currentTarget.contains(event.relatedTarget as Node | null)) dragging = false;
	}

	function handleDrop(event: DragEvent): void {
		const data = event.dataTransfer;
		if (!hasFiles(data)) return;
		event.preventDefault();
		dragging = false;
		if (!accepting) return;
		const { files, folders } = droppedFiles(data);
		void addFiles(files, folders);
	}

	// Only a paste while the focus is in the panel: a paste is sent at once.
	function handlePaste(event: ClipboardEvent): void {
		if (!accepting) return;
		const images = pastedImages(event.clipboardData, t.pastedName());
		if (images.length === 0) return;
		event.preventDefault();
		void addFiles(images);
	}

	function triggerUpload(): void {
		if (!uploading) fileInput?.click();
	}

	function handleInputClick(event: MouseEvent): void {
		if (uploading) event.preventDefault();
	}

	function handleFileChange(event: Event): void {
		const input = event.currentTarget as HTMLInputElement;
		const files = Array.from(input.files ?? []);
		input.value = ''; // allow re-selecting the same file later
		void addFiles(files);
	}

	/** Left in place, "files added" would be read out again as the focus passes it. */
	function clearAdded(): void {
		if (!uploading) announcement = '';
	}

	async function handleDelete(item: AttachmentMeta): Promise<void> {
		if (askedIds.has(item.id)) return;
		askedIds.add(item.id);
		clearAdded();
		const owner = currentClient;
		const sameRecord = trackRecord();
		const asked = destinationToken;
		const list = listToken;
		const focused = document.activeElement;
		const opener = focused && panel?.contains(focused) ? focused : null;
		try {
			const confirmed = await confirmDelete(t.deleteConfirm(item.fileName), item);
			if (opener) recoverFocus(opener);
			// The answer is for what was on screen when it was asked. The props are
			// compared too: the effect that counts runs only after they changed.
			if (!confirmed || asked !== destinationToken || !canWrite || !sameRecord()) return;
			deletingIds = [...deletingIds, item.id];
			actionError = null;
			await owner.remove(item.id);
			if (!sameRecord()) return;
			// Again: an upload may have ended in the meantime.
			clearAdded();
			await reload(resource, resourceId);
		} catch (err) {
			if (sameRecord()) actionError = errorMessage(err, { unknown: t.unknownError });
		} finally {
			if (list === listToken) {
				askedIds.delete(item.id);
				deletingIds = deletingIds.filter((id) => id !== item.id);
			}
		}
	}

	async function handleDownload(item: AttachmentMeta): Promise<void> {
		if (downloadingIds.includes(item.id)) return;
		downloadingIds = [...downloadingIds, item.id];
		actionError = null;
		const list = listToken;
		try {
			const url = await client.downloadUrl(item);
			try {
				if (!canSave()) return;
				const a = document.createElement('a');
				a.href = url;
				a.download = item.fileName;
				document.body.appendChild(a);
				a.click();
				document.body.removeChild(a);
			} finally {
				URL.revokeObjectURL(url);
			}
		} catch (err) {
			if (list === listToken) actionError = errorMessage(err, { unknown: t.unknownError });
		} finally {
			if (list === listToken) downloadingIds = downloadingIds.filter((id) => id !== item.id);
		}
	}
</script>

<!-- The drop and paste handlers add to the button, which does everything alone. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
	class="panel"
	bind:this={panel}
	ondragenter={handleDragOver}
	ondragover={handleDragOver}
	ondragleave={handleDragLeave}
	ondrop={handleDrop}
	onpaste={handlePaste}
>
	<header class="header">
		<h2 bind:this={heading} tabindex="-1">{title}</h2>
		{#if canWrite}
			<!-- `aria-disabled`, not `disabled`: a batch must not drop the focus. -->
			<div class="upload">
				<button
					type="button"
					bind:this={uploadButton}
					onclick={triggerUpload}
					aria-disabled={uploading}
					aria-describedby={hintId}
				>
					{#if progress === null}
						{t.upload()}
					{:else if progress.total === 1}
						{t.uploading()}
					{:else}
						{t.uploading()} ({progress.current}/{progress.total})
					{/if}
				</button>
				<input
					class="file-input"
					type="file"
					multiple
					bind:this={fileInput}
					onclick={handleInputClick}
					onchange={handleFileChange}
					aria-disabled={uploading}
					aria-label={t.uploadAriaLabel(title)}
					aria-describedby={hintId}
				/>
			</div>
		{/if}
	</header>

	{#if canWrite}
		<p class="hint" id={hintId}>{t.addHint()}</p>
		<p class="announcement" aria-live="polite">{announcement}</p>
	{/if}

	{#if sending?.shown}
		<div class="transfer">
			<span class="file-name">{sending.name}</span>
			<UploadProgress
				name={sending.name}
				bytes={sending.bytes}
				amount={(done, size) => t.uploadAmount(formatFileSize(done), formatFileSize(size))}
				processing={t.uploadProcessing()}
			/>
		</div>
	{/if}

	{#if failures.length > 0}
		<ul class="failures">
			{#each failures as failure, index (index)}
				<li class="message message--error" role="alert">
					{t.uploadFailed(failure.name, failure.reason)}
				</li>
			{/each}
		</ul>
	{/if}
	{#if actionError}
		<p class="message message--error" role="alert">{actionError}</p>
	{/if}

	{#if loading}
		<p class="message" role="status" aria-live="polite">{t.loading()}</p>
	{:else if error}
		<div class="message message--error">
			<p role="alert">{error}</p>
			<button type="button" class="retry" onclick={retry}>{t.retry()}</button>
		</div>
	{:else if items.length === 0}
		<p class="message">{t.empty()}</p>
	{:else}
		{#if grouped.withThumbnail.length > 0}
			<ul class="thumb-grid">
				{#each grouped.withThumbnail as item (item.id)}
					<li class="thumb-tile">
						<button
							type="button"
							class="thumb-button"
							onclick={() => void handleDownload(item)}
							aria-disabled={downloadingIds.includes(item.id)}
							title={item.fileName}
							aria-label={t.actionLabel(t.download(), item.fileName)}
						>
							{#if thumbnails.get(item.id)}
								<img src={thumbnails.get(item.id)} alt={item.fileName} />
							{:else}
								<span class="thumb-fallback">{fileTypeLabel(item.fileName)}</span>
							{/if}
						</button>
						<span class="file-name">{item.fileName}</span>
						<span class="file-size">{formatFileSize(item.sizeBytes)}</span>
						{#if canWrite}
							<button
								type="button"
								class="delete-btn"
								aria-label={t.actionLabel(t.remove(), item.fileName)}
								onclick={() => void handleDelete(item)}
								aria-disabled={deletingIds.includes(item.id)}
							>
								{t.remove()}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}

		{#if grouped.withoutThumbnail.length > 0}
			<ul class="file-list">
				{#each grouped.withoutThumbnail as item (item.id)}
					<li class="file-row">
						<span class="badge">{fileTypeLabel(item.fileName)}</span>
						<span class="file-name">{item.fileName}</span>
						<span class="file-size">{formatFileSize(item.sizeBytes)}</span>
						{#if onOpen && canOpen?.(item)}
							<button
								type="button"
								class="open-btn"
								aria-label={t.actionLabel(t.open(), item.fileName)}
								onclick={() => onOpen(item)}
							>
								{t.open()}
							</button>
						{/if}
						<button
							type="button"
							aria-label={t.actionLabel(t.download(), item.fileName)}
							onclick={() => void handleDownload(item)}
							aria-disabled={downloadingIds.includes(item.id)}
						>
							{t.download()}
						</button>
						{#if canWrite}
							<button
								type="button"
								class="delete-btn"
								aria-label={t.actionLabel(t.remove(), item.fileName)}
								onclick={() => void handleDelete(item)}
								aria-disabled={deletingIds.includes(item.id)}
							>
								{t.remove()}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	{/if}

	{#if dragging && accepting}
		<!-- Laid over the panel: nothing moves, and it takes no pointer events. -->
		<div class="drop-overlay">{t.dropHint()}</div>
	{/if}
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
		/* Standard preset: no-op (var(--banto-backdrop) is `none`); glass
		   preset opts in by overriding it (spec §9), same as the card this
		   panel visually matches. */
		backdrop-filter: var(--banto-backdrop, none);
	}

	.header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-3);
	}

	h2 {
		margin: 0;
		font-size: var(--banto-font-size-md);
		font-weight: 600;
		color: var(--banto-text);
	}

	h2:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: 2px;
	}

	.upload {
		position: relative;
	}

	.hint {
		margin: 0;
		font-size: var(--banto-font-size-xs);
		color: var(--banto-text-muted);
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

	.transfer {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
	}

	.failures {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.drop-overlay {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		border: var(--banto-border-width-strong) dashed var(--banto-primary);
		border-radius: var(--banto-radius-lg);
		background: var(--banto-surface);
		opacity: 0.9;
		color: var(--banto-text);
		font-size: var(--banto-font-size-md);
		font-weight: 600;
		pointer-events: none;
	}

	.file-input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		opacity: 0;
		cursor: pointer;
	}

	.file-input[aria-disabled='true'] {
		cursor: not-allowed;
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
		cursor: pointer;
		transition: background var(--banto-duration-fast) var(--banto-ease-out);
	}

	button:hover:not(:disabled, [aria-disabled='true']) {
		background: var(--banto-primary-solid-hover);
	}

	button:disabled,
	button[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.file-list button:not(.delete-btn) {
		background: var(--banto-surface-hover);
		color: var(--banto-text);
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

	.message--error {
		color: var(--banto-danger-tint-text);
	}

	.thumb-grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
		gap: var(--banto-space-3);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.thumb-tile {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--banto-space-1);
	}

	.thumb-button {
		width: 100%;
		aspect-ratio: 1;
		padding: 0;
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface-subtle);
		overflow: hidden;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.thumb-button img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.thumb-fallback {
		font-size: var(--banto-font-size-xs);
		font-weight: 700;
		letter-spacing: 0.03em;
		color: var(--banto-text-muted);
	}

	.file-list {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.file-row {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		padding: var(--banto-space-2) var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
	}

	.badge {
		flex: none;
		padding: var(--banto-space-1) var(--banto-space-2);
		border-radius: var(--banto-radius-sm);
		background: var(--banto-surface-subtle);
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-xs);
		font-weight: 700;
		letter-spacing: 0.03em;
	}

	.file-name {
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.thumb-tile .file-name {
		max-width: 104px;
	}

	.file-row .file-name {
		flex: 1;
	}

	/* One button more: on a narrow screen the buttons go to the next line. */
	.file-row:has(.open-btn) {
		flex-wrap: wrap;
	}

	.file-row:has(.open-btn) .file-name {
		flex-basis: 8rem;
		min-width: 0;
	}

	.file-row:has(.open-btn) button {
		white-space: nowrap;
	}

	.file-size {
		flex: none;
		font-size: var(--banto-font-size-xs);
		color: var(--banto-text-muted);
	}
</style>
