<script lang="ts">
	/**
	 * Files of the record (`type: 'file'`, downstream-requests-2026-11-plan
	 * §4.12, Issue #714). Every byte goes through the injected
	 * `def.file.client` (the app's attachments client fits as it is): forms
	 * adds no operation and holds no data contract.
	 *
	 * - `parentId` given (the record exists - edit): the record's files are
	 *   listed; a chosen file is uploaded at once, a delete is immediate
	 *   (after `confirmRemove`). Like `@banto/attachments`' `AttachmentsPanel`.
	 * - no `parentId` (a new record): chosen files wait in the value
	 *   (`pending`). The app sends them with `uploadPendingFiles` after the
	 *   create succeeded. A file the client refused stays in the list with the
	 *   rejection, and can be tried again once `parentId` is there.
	 *
	 * `accept` / `maxFileSize` / `maxFiles` / `required` are checked on screen
	 * only (see `FileFieldConfig`). A rejection of the client - also one stricter
	 * than those - is shown as it is.
	 *
	 * Files also come in by a drop on the field and by pasting an image while the
	 * focus is in it; all three go through the same checks (`addFiles`).
	 *
	 * Like `RadioField`: a `fieldset` + `legend`, `id` on the button that opens
	 * the picker, `aria-describedby` on the fieldset, no label drawn by `BantoForm`.
	 * The button carries the description too: NVDA does not read a `group`'s (#1349).
	 */
	import { onDestroy, tick, untrack } from 'svelte';
	import type {
		FieldDef,
		FileFieldClient,
		FileFieldMeta,
		FileFieldValue,
		PendingFile
	} from '../types';
	import { pickFiles, type ValidationMessages } from '../validate';
	import {
		defaultFileFieldMessages,
		fileValueOf,
		formatFileSize,
		listAfterChanges,
		onRecordFilesChanged,
		uploadPending,
		watchTransfers,
		type FileFieldMessages,
		type FileTransfer
	} from './file';
	import { droppedFiles, hasFiles, pastedImages } from './intake';
	import UploadProgress from './UploadProgress.svelte';

	interface Props {
		def: FieldDef;
		id?: string;
		class?: string;
		'aria-describedby'?: string;
		value: unknown;
		error?: string;
		disabled?: boolean;
		/** The record the files belong to. `null` / omitted: the record does not exist yet. */
		parentId?: string | number | null;
		/** Texts of the field; defaults are Japanese. */
		messages?: Partial<FileFieldMessages>;
		/** Messages of the on-screen checks of a picked file (`fileTooLarge` etc.); `BantoForm` passes the store's. */
		validationMessages?: ValidationMessages;
		onInput: (value: FileFieldValue) => void;
		onBlur?: () => void;
	}

	let {
		def,
		id,
		class: className,
		'aria-describedby': describedBy,
		value,
		error,
		disabled = false,
		parentId = null,
		messages,
		validationMessages,
		onInput,
		onBlur
	}: Props = $props();

	const t = $derived({ ...defaultFileFieldMessages, ...messages });
	const config = $derived(def.file);
	const isDisabled = $derived(disabled || !!def.readonly);
	const current = $derived(fileValueOf(value));
	const hasParent = $derived(parentId !== null && parentId !== undefined);

	let loading = $state(false);
	let loadError = $state<string | null>(null);
	/** Every upload on its way, by entry key (see `watchTransfers`). */
	let transfers = $state.raw<ReadonlyMap<string, FileTransfer>>(new Map());
	let removingIds = $state<number[]>([]);
	/** Deletes whose confirmation is open (not reactive: only stops a second start). */
	const confirmingIds = new Set<number>();
	/** The files the last pick refused, each with its reason. */
	let refused = $state<string[]>([]);
	let actionError = $state<string | null>(null);

	let inputEl: HTMLInputElement | undefined = $state();
	let chooseEl: HTMLButtonElement | undefined = $state();

	const count = $derived((current.existing?.length ?? 0) + current.pending.length);
	const full = $derived(config?.maxFiles !== undefined && count >= config.maxFiles);
	// With a record, nothing is sent or deleted until its list is known.
	const ready = $derived(!hasParent || (!loading && loadError === null));

	// A drop or a paste waits for a known list and for the files being sent.
	const sending = $derived(current.pending.some((entry) => transfers.has(entry.key)));
	const accepting = $derived(!isDisabled && ready && !full && !sending);
	const hintId = $props.id();
	const chooseDescribedBy = $derived(
		[describedBy, isDisabled || full || error ? '' : hintId].filter(Boolean).join(' ') || undefined
	);
	let dragging = $state(false);

	/** The value as it is NOW (an await may have passed since the last render). */
	function latest(): FileFieldValue {
		return fileValueOf(value);
	}

	// ONE place for "whose files are these" (conventions §8). Every operation of
	// the field - the list, an upload run, a delete - takes the owner when it
	// starts (`takeOwner`) and asks it again after every await:
	//
	// - `same()`: the value is still the one of that record, through that client
	//   and resource. Only then an answer is written into the value.
	// - `shown()`: `same()`, and the field is still on screen. Only then anything
	//   more is SENT. The field going away (hidden by `visibleWhen`) is NOT a
	//   change of owner: what was sent still settles in the value, nothing more
	//   is sent or deleted from a field nobody sees.
	//
	// `ownerToken` moves when the record / client / resource change (the effect
	// below). The props are compared too, ALWAYS: that effect runs after they
	// changed, and not at all once the field is gone - but the form that passes
	// `parentId` lives on, so a record that changes while (or as) the field is
	// hidden is still seen here.
	let ownerToken = 0;
	let destroyed = false;
	onDestroy(() => {
		destroyed = true;
	});
	// Deletes that succeeded for this owner. A list read before one of them was
	// settled may still name the file - also while the value does not know its
	// files (a reset), where there is nothing to take the file out of.
	let removedIds = new Set<number>();

	interface Owner {
		client: FileFieldClient;
		resource: string;
		target: string | number;
		same: () => boolean;
		shown: () => boolean;
	}

	function takeOwner(): Owner | null {
		const target = parentId;
		const client = config?.client;
		const resource = config?.resource;
		if (!client || resource === undefined || target === null || target === undefined) return null;
		const token = ownerToken;
		const same = () =>
			token === ownerToken &&
			parentId === target &&
			def.file?.client === client &&
			def.file?.resource === resource;
		return { client, resource, target, same, shown: () => !destroyed && same() };
	}

	// On top of the owner, the list has a generation of its own: a newer load (or
	// the field going away) makes an older answer stale.
	let loadToken = 0;

	async function load(): Promise<void> {
		const owner = takeOwner();
		if (!owner) return;
		const token = ++loadToken;
		loading = true;
		loadError = null;
		// An upload may end while the list is on its way (the app's
		// `uploadPendingFiles` after a create): the answer must not undo it.
		const before = latest().existing;
		try {
			const answer = await owner.client.list(owner.resource, String(owner.target));
			if (token !== loadToken || !owner.shown()) return;
			const list = answer.filter((meta) => !removedIds.has(meta.id));
			const now = latest();
			onInput({
				existing: listAfterChanges(list, before, now.existing),
				pending: now.pending
			});
		} catch (err) {
			if (token !== loadToken) return;
			loadError = t.loadFailed(err);
		} finally {
			if (token === loadToken) loading = false;
		}
	}

	// Deriveds, so that a parent which passes the same values again does not
	// count as a change of owner.
	const ownerId = $derived(parentId);
	const ownerClient = $derived(config?.client);
	const ownerResource = $derived(config?.resource);

	$effect(() => {
		// Tracked: the record and where its files are. Everything else is untracked.
		const target = ownerId;
		void ownerClient;
		void ownerResource;
		untrack(() => {
			ownerToken += 1;
			removedIds = new Set();
			loadToken += 1;
			loading = false;
			loadError = null;
			if (target === null || target === undefined) {
				// A record that does not exist has no files: known, and empty - also
				// when the value still lists the files of the record shown before.
				const now = latest();
				if (now.existing === null || now.existing.length > 0) {
					onInput({ existing: [], pending: now.pending });
				}
				removingIds = [];
				return;
			}
			void load();
		});
		return () => {
			loadToken += 1;
		};
	});

	// The value went back to "not known" under the same owner: the store was
	// reset (or replaced). Say again what the record has - nothing for a record
	// that does not exist (so `required` is judged), the list read again otherwise.
	const unknown = $derived(current.existing === null);

	$effect(() => {
		if (!unknown) return;
		untrack(() => {
			const now = latest();
			if (now.existing !== null) return;
			if (!hasParent) {
				refused = [];
				actionError = null;
				onInput({ existing: [], pending: now.pending });
				return;
			}
			// A load on its way (the first one, or the owner's) answers for this value too;
			// a failed one keeps its message and its reload button.
			if (!loading && loadError === null) {
				refused = [];
				actionError = null;
				void load();
			}
		});
	});

	// The record's files changed without the value saying so (see `onRecordFilesChanged`).
	$effect(() =>
		onRecordFilesChanged((client, resource, id) => {
			const owner = takeOwner();
			if (!owner || owner.client !== client || owner.resource !== resource) return;
			if (String(owner.target) === id) void load();
		})
	);

	$effect(() => watchTransfers((now) => (transfers = now)));

	function upload(keys: string[]): void {
		const owner = takeOwner();
		if (!config || !owner) return;
		void uploadPending({
			config,
			parentId: owner.target,
			read: () => value,
			write: onInput,
			isCurrent: owner.same,
			// A field that got disabled or readonly keeps the rest: they stay chosen.
			canSend: () => owner.shown() && !isDisabled,
			// The value was reset while the file was on its way: it is the record's, so read the list again.
			onDetached: () => {
				if (owner.shown()) void load();
			},
			keys,
			messages
		});
	}

	function handlePick(event: Event & { currentTarget: HTMLInputElement }): void {
		const input = event.currentTarget;
		const files = Array.from(input.files ?? []);
		// So picking the same file again fires `change` again.
		input.value = '';
		addFiles(files);
	}

	/** The one way in, for the picker, a drop and a paste. */
	function addFiles(files: File[], folders: string[] = []): void {
		if (isDisabled || !ready || files.length + folders.length === 0) return;
		const picked = pickFiles(def, value, files, validationMessages);
		refused = [
			...folders.map((name) => t.rejected(name, t.folderRefused())),
			...picked.refused.map(({ file, message }) => t.rejected(file.name, message))
		];
		if (picked.accepted.length === 0) return;
		const now = latest();
		onInput({ existing: now.existing, pending: [...now.pending, ...picked.accepted] });
		// The record exists: send right away. Otherwise they wait for the create.
		if (hasParent) upload(picked.accepted.map((entry) => entry.key));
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
		// Moving between the field's own children is not leaving.
		if (!event.currentTarget.contains(event.relatedTarget as Node | null)) dragging = false;
	}

	function handleDrop(event: DragEvent): void {
		const data = event.dataTransfer;
		if (!hasFiles(data)) return;
		event.preventDefault();
		dragging = false;
		if (!accepting) return;
		const { files, folders } = droppedFiles(data);
		addFiles(files, folders);
	}

	// Only a paste while the focus is in the field: with a record, it is sent at once.
	function handlePaste(event: ClipboardEvent): void {
		if (!accepting) return;
		const images = pastedImages(event.clipboardData, t.pastedName());
		if (images.length === 0) return;
		event.preventDefault();
		addFiles(images);
	}

	/** The row with the pressed button is gone: keep the focus in the field. */
	function focusChoose(): void {
		void tick().then(() => chooseEl?.focus());
	}

	function cancelPending(entry: PendingFile): void {
		const now = latest();
		onInput({
			existing: now.existing,
			pending: now.pending.filter((item) => item.key !== entry.key)
		});
		focusChoose();
	}

	async function removeExisting(meta: FileFieldMeta): Promise<void> {
		// The file is of THIS record, through THIS client: the owner is taken now,
		// and asked again after the confirmation and after the answer.
		const owner = takeOwner();
		if (!config || !owner || !ready || confirmingIds.has(meta.id)) return;
		const confirm = config.confirmRemove ?? ((message: string) => window.confirm(message));
		confirmingIds.add(meta.id);
		try {
			if (!(await confirm(t.removeConfirm(meta.fileName), meta))) return;
		} finally {
			confirmingIds.delete(meta.id);
		}
		// Another record is shown now (or the field is hidden): nothing is deleted.
		if (!owner.shown()) return;
		removingIds = [...removingIds, meta.id];
		actionError = null;
		try {
			await owner.client.remove(meta.id);
			if (!owner.same()) return;
			// Remembered for a list that was read before this: it must not bring the file back.
			removedIds.add(meta.id);
			const now = latest();
			if (now.existing !== null) {
				onInput({
					existing: now.existing.filter((item) => item.id !== meta.id),
					pending: now.pending
				});
			}
			if (owner.shown()) focusChoose();
		} catch (err) {
			if (owner.shown()) actionError = t.removeFailed(err);
		} finally {
			removingIds = removingIds.filter((item) => item !== meta.id);
		}
	}

	function handleFocusOut(event: FocusEvent & { currentTarget: HTMLFieldSetElement }) {
		if (isDisabled || event.currentTarget.contains(event.relatedTarget as Node | null)) return;
		onBlur?.();
	}
</script>

<!-- The drop and paste handlers add to the button, which does everything alone. -->
<fieldset
	class={['group', className]}
	class:muted={def.readonly}
	aria-describedby={describedBy}
	disabled={isDisabled}
	data-invalid={error ? '' : undefined}
	onfocusout={handleFocusOut}
	ondragenter={handleDragOver}
	ondragover={handleDragOver}
	ondragleave={handleDragLeave}
	ondrop={handleDrop}
	onpaste={handlePaste}
>
	<legend class="legend">
		{def.label}
		{#if def.required}<span class="required">*</span>{/if}
	</legend>

	<div class="pick">
		<input
			bind:this={inputEl}
			type="file"
			hidden
			tabindex="-1"
			multiple={config?.maxFiles !== 1}
			accept={config?.accept}
			data-file-input
			onchange={handlePick}
		/>
		<button
			bind:this={chooseEl}
			type="button"
			class="choose"
			{id}
			disabled={!ready || full}
			onclick={() => inputEl?.click()}
			aria-describedby={chooseDescribedBy}
		>
			{t.choose()}
		</button>
	</div>

	{#if !isDisabled && !full}
		<p class="note" id={hintId}>{t.addHint()}</p>
	{/if}

	{#if hasParent && loading}
		<p class="note" role="status">{t.loading()}</p>
	{:else if loadError}
		<p class="problem">
			<span role="alert">{loadError}</span>
			<button type="button" class="action" onclick={() => void load()}>{t.reload()}</button>
		</p>
	{/if}

	{#if count > 0}
		<ul class="files" aria-label={t.listLabel(def)}>
			{#each current.existing ?? [] as meta (meta.id)}
				<li class="file" data-file-state="existing">
					<span class="name">{meta.fileName}</span>
					<span class="size">{formatFileSize(meta.sizeBytes)}</span>
					<button
						type="button"
						class="action"
						aria-label={t.actionLabel(t.remove(), meta.fileName)}
						disabled={!hasParent || !ready || removingIds.includes(meta.id)}
						onclick={() => void removeExisting(meta)}
					>
						{t.remove()}
					</button>
				</li>
			{/each}
			{#each current.pending as entry (entry.key)}
				{const transfer = $derived(transfers.get(entry.key))}
				{const busy = $derived(transfer !== undefined)}
				{const again = $derived(entry.error ? t.retry() : t.upload())}
				<li class="file" data-file-state={busy ? 'uploading' : entry.error ? 'failed' : 'pending'}>
					<span class="name">{entry.file.name}</span>
					<span class="size">{formatFileSize(entry.file.size)}</span>
					<span class="state">{busy ? t.uploading() : t.pending()}</span>
					{#if hasParent && !busy}
						<button
							type="button"
							class="action"
							aria-label={t.actionLabel(again, entry.file.name)}
							disabled={!ready}
							onclick={() => upload([entry.key])}
						>
							{again}
						</button>
					{/if}
					<button
						type="button"
						class="action"
						aria-label={t.actionLabel(t.cancel(), entry.file.name)}
						disabled={busy}
						onclick={() => cancelPending(entry)}
					>
						{t.cancel()}
					</button>
					{#if transfer?.shown}
						<UploadProgress
							name={entry.file.name}
							bytes={transfer.bytes}
							amount={(sent, total) => t.uploadAmount(formatFileSize(sent), formatFileSize(total))}
							processing={t.uploadProcessing()}
						/>
					{/if}
					{#if entry.error && !busy}
						<span class="file-error" role="alert">{entry.error}</span>
					{/if}
				</li>
			{/each}
		</ul>
	{:else if current.existing !== null && !loading}
		<p class="note">{t.empty()}</p>
	{/if}

	{#if !hasParent && current.pending.length > 0}
		<p class="note">{t.pendingNote()}</p>
	{/if}
	{#each refused as line, index (index)}
		<p class="problem" role="alert">{line}</p>
	{/each}
	{#if actionError}
		<p class="problem" role="alert">{actionError}</p>
	{/if}

	{#if dragging && accepting}
		<!-- Laid over the field: nothing moves, and it takes no pointer events. -->
		<div class="drop-overlay">{t.dropHint()}</div>
	{/if}
</fieldset>

<style>
	.group {
		position: relative;
		min-width: 0;
		margin: 0;
		padding: 0;
		border: 0;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.group:disabled {
		opacity: 0.5;
	}

	.legend {
		padding: 0;
		font-size: var(--banto-font-size-md);
		color: var(--banto-text-muted);
	}

	.required {
		color: var(--banto-danger);
		margin-left: var(--banto-space-1);
	}

	.pick {
		display: flex;
	}

	.drop-overlay {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		border: var(--banto-border-width-strong) dashed var(--banto-primary);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface);
		opacity: 0.9;
		color: var(--banto-text);
		pointer-events: none;
	}

	button {
		box-sizing: border-box;
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-md);
		background: transparent;
		color: var(--banto-text);
		font: inherit;
		cursor: pointer;
		transition: background var(--banto-duration-fast) var(--banto-ease-out);
	}

	button:hover:not(:disabled) {
		background: var(--banto-surface-hover);
	}

	button:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: var(--banto-border-width);
		box-shadow: var(--banto-focus-ring);
	}

	button:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.choose {
		min-height: var(--banto-control-height);
		padding: 0 var(--banto-space-4);
	}

	.group[data-invalid] .choose {
		border-color: var(--banto-danger);
	}

	.action {
		padding: var(--banto-space-1) var(--banto-space-2);
		font-size: var(--banto-font-size-sm);
	}

	.files {
		margin: 0;
		padding: 0;
		list-style: none;
		display: flex;
		flex-direction: column;
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
	}

	.file {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-1) var(--banto-space-2);
		padding: var(--banto-space-2);
		color: var(--banto-text);
	}

	.file + .file {
		border-top: var(--banto-border-width) solid var(--banto-border);
	}

	.name {
		flex: 1 1 8em;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.size,
	.state {
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
		white-space: nowrap;
	}

	.file-error {
		flex-basis: 100%;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-danger);
	}

	.note {
		margin: 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.problem {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2);
		font-size: var(--banto-font-size-sm);
		color: var(--banto-danger);
	}
</style>
