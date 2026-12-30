<!--
	The bulk edit dialog of the resource list (#1362,
	docs/design/bulk-edit-design.md §6). The page calls `start()` at the press;
	the decisions (what is sent, what an answer means) are in `bulkEdit.ts`.
	The dialog is the confirmation too: it shows the count and the values.
-->
<script module lang="ts">
	import type { BulkEditAfter, BulkEditRequest } from './bulkEdit';

	/** One press of "edit selected", with what the page knows about its screen. */
	export interface BulkEditSession extends BulkEditRequest {
		/** `captureSendGuard`'s function, captured at the press. */
		canSend: () => boolean;
		/** Is the session the press was made in still the current one (and the page alive)? */
		sessionCurrent: () => boolean;
		/** `captureViewGuard`'s function, captured at the press. */
		sameView: () => boolean;
		/** The page's part of the effects: selection, versions, reload. */
		apply: (after: BulkEditAfter) => void;
	}
</script>

<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { getDataProvider, type UpdateManyItem } from '@banto/admin-core';
	import { BantoForm, createFormStore, type FieldDef, type FormStore } from '@banto/forms';
	import { Button, Modal } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import {
		formatCount,
		formMessages,
		formValidationMessages,
		referenceFieldMessages
	} from '#lib/banto/i18n.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import {
		BULK_EDIT_MAX_ROWS,
		afterBulkEdit,
		bulkEditChanges,
		bulkEditSchema,
		isBulkEditEmpty,
		prepareBulkEdit,
		sendBulkEdit,
		splitBulkEditErrors,
		type BulkEditOutcome,
		type BulkEditPrepared
	} from './bulkEdit';

	interface Props {
		resource: string;
		/** `bulkEditFieldsOf(definition)`. */
		fields: FieldDef[];
	}

	let { resource, fields }: Props = $props();

	const notify = createUserNotify();
	const uid = $props.id();

	let open = $state(false);
	/** `locked`: what was entered stays on screen, and only closing is left. */
	let phase: 'collecting' | 'ready' | 'sending' | 'locked' = $state('collecting');
	let session: BulkEditSession | null = null;
	/** The records counted on screen: exactly what is sent. */
	let items: UpdateManyItem[] | null = $state.raw(null);
	let chosen: ReadonlySet<string> = $state.raw(new Set());
	let store: FormStore | null = $state.raw(null);
	/** Why nothing was sent or changed (read out as an alert). */
	let problems: string[] = $state.raw([]);
	let problemsEl: HTMLDivElement | undefined = $state();

	const schema = $derived(bulkEditSchema(fields, (name) => chosen.has(name)));
	const chosenFields = $derived(fields.filter((field) => chosen.has(field.name)));
	/** What a chosen field will do to every row, where the input alone does not say it. */
	const notes = $derived.by(() => {
		if (!store) return [];
		const values = store.values;
		return chosenFields.flatMap((field) => {
			const label = field.label;
			if (field.type === 'checkbox') {
				return values[field.name]
					? [m['resource.bulkEditWillCheck']({ label })]
					: [m['resource.bulkEditWillUncheck']({ label })];
			}
			return !field.required && isBulkEditEmpty(values[field.name])
				? [m['resource.bulkEditWillClear']({ label })]
				: [];
		});
	});

	let destroyed = false;
	onDestroy(() => {
		destroyed = true;
	});

	export async function start(next: BulkEditSession): Promise<void> {
		if (open) return;
		session = next;
		items = null;
		chosen = new Set();
		store = createFormStore(
			bulkEditSchema(fields, (name) => chosen.has(name)),
			undefined,
			formValidationMessages()
		);
		problems = [];
		phase = 'collecting';
		open = true;
		const provider = getDataProvider();
		const prepared = await prepareBulkEdit(next, {
			getList: (params) => provider.getList<Record<string, unknown>>(resource, params),
			canSend: next.canSend
		});
		// Closed (or reopened) while the rows were read.
		if (destroyed || session !== next || !open) return;
		if (prepared.kind !== 'ready') {
			await finish(next, prepared);
			return;
		}
		items = prepared.items;
		phase = 'ready';
	}

	function toggle(name: string, on: boolean): void {
		const next = new Set(chosen);
		if (on) next.add(name);
		else next.delete(name);
		chosen = next;
		problems = [];
		// The value stays for when the field is chosen again; its error does not.
		if (!on && store?.errors[name]) {
			const errors = { ...store.errors };
			delete errors[name];
			store.errors = errors;
		}
	}

	async function submit(values: Record<string, unknown>): Promise<void> {
		const current = session;
		const records = items;
		const updateMany = getDataProvider().updateMany;
		if (phase !== 'ready' || !current || !records || !store || !updateMany) return;
		const built = bulkEditChanges(fields, chosen, values);
		if (!built.ok) {
			if (built.reason === 'requiredEmpty') {
				store.setServerErrors(
					built.fields.map((field) => ({ field, message: m['validation.required']() }))
				);
			} else {
				await showProblems([m['resource.bulkEditNoFields']()]);
			}
			return;
		}
		problems = [];
		phase = 'sending';
		const outcome = await sendBulkEdit(records, built.changes, {
			updateMany: (request) => updateMany.call(getDataProvider(), resource, request),
			canSend: current.canSend
		});
		if (destroyed || session !== current) return;
		await finish(current, outcome);
	}

	type Ending = BulkEditOutcome | Exclude<BulkEditPrepared, { kind: 'ready' }>;

	function sentences(outcome: Ending): string[] {
		switch (outcome.kind) {
			case 'done':
				return [
					outcome.unchanged > 0
						? m['resource.bulkEditDoneUnchanged']({
								count: formatCount(outcome.updated),
								unchanged: formatCount(outcome.unchanged)
							})
						: m['resource.bulkEditDone']({ count: formatCount(outcome.updated) })
				];
			case 'unknown':
				return [m['resource.bulkEditUnknown']()];
			case 'stale':
				return [m['resource.bulkEditViewChanged']()];
			case 'tooMany':
				return [m['resource.bulkEditTooMany']({ max: formatCount(BULK_EDIT_MAX_ROWS) })];
			case 'versionMissing':
				return [m['resource.bulkEditVersionMissing']()];
			case 'noRows':
				return [m['resource.bulkEditNoRows']()];
			case 'changed':
				return [m['resource.bulkEditChanged']()];
			case 'error':
				return [outcome.message];
			case 'refused':
				if (outcome.reason === 'conflict') return [m['resource.bulkEditConflict']()];
				if (outcome.reason === 'badRequest') return [m['resource.bulkEditRejected']()];
				if (outcome.reason === 'validation') return [m['resource.bulkEditRefused']()];
				return [outcome.message];
		}
	}

	async function finish(current: BulkEditSession, outcome: Ending): Promise<void> {
		const after = afterBulkEdit(outcome, {
			sessionCurrent: current.sessionCurrent(),
			sameView: current.sameView()
		});
		let said = after.say === null ? [] : sentences(outcome);
		let underFields = false;
		if (after.say === 'dialog' && outcome.kind === 'refused' && store) {
			const split = splitBulkEditErrors(outcome.fieldErrors, chosen);
			underFields = split.fields.length > 0;
			said = [...said, ...split.general];
			// Before `submit` returns: `BantoForm` then moves to the first of them.
			store.setServerErrors(split.fields);
		}
		if (after.dialog === 'close') open = false;
		else phase = after.dialog === 'locked' ? 'locked' : 'ready';
		if (after.say === 'toast') {
			for (const message of said) notify(outcome.kind === 'done' ? 'success' : 'error', message);
		}
		current.apply(after);
		if (after.say === 'dialog') {
			await showProblems(said, !underFields);
		}
	}

	/** Show why, and put the focus there: the controls it was on were disabled. */
	async function showProblems(messages: string[], focus = true): Promise<void> {
		problems = messages;
		await tick();
		if (focus) problemsEl?.focus();
	}
</script>

<Modal
	{open}
	title={m['resource.bulkEditTitle']()}
	messages={{ overlayClose: () => m['common.close']() }}
	width="480px"
	onRequestClose={() => phase !== 'sending'}
	onclose={() => (open = false)}
	focusFallback={() => document.querySelector<HTMLElement>('.banto-grid')}
>
	<div class="bulk-edit">
		{#if items}
			<p class="count">{m['resource.bulkEditCount']({ count: formatCount(items.length) })}</p>
		{:else if phase === 'collecting'}
			<p class="count" role="status">{m['resource.bulkEditCollecting']()}</p>
		{/if}
		{#if problems.length > 0}
			<div class="problems" role="alert" tabindex="-1" bind:this={problemsEl}>
				{#each problems as problem, index (index)}
					<p>{problem}</p>
				{/each}
			</div>
		{/if}
		{#if items && store}
			<fieldset
				class="choices"
				disabled={phase !== 'ready'}
				aria-describedby={chosen.size === 0 ? `${uid}-none` : undefined}
			>
				<legend>{m['resource.bulkEditFields']()}</legend>
				{#each fields as field (field.name)}
					<label class="choice">
						<input
							type="checkbox"
							checked={chosen.has(field.name)}
							onchange={(event) => toggle(field.name, event.currentTarget.checked)}
						/>
						<span>{field.label}</span>
					</label>
				{/each}
			</fieldset>
			<p class="hint" id="{uid}-none" hidden={chosen.size > 0}>
				{m['resource.bulkEditNoFields']()}
			</p>
			<BantoForm
				appearance="underline"
				{schema}
				{store}
				onSubmit={submit}
				submitting={phase === 'sending'}
				readOnly={phase === 'locked'}
				submitLabel={m['resource.bulkEditSubmit']({ count: formatCount(items.length) })}
				beforeFooter={notes.length > 0 ? changeNotes : undefined}
				referenceMessages={referenceFieldMessages()}
				formMessages={formMessages()}
			>
				<Button variant="secondary" disabled={phase === 'sending'} onclick={() => (open = false)}>
					{phase === 'locked' ? m['common.close']() : m['common.cancel']()}
				</Button>
			</BantoForm>
		{:else}
			<div class="actions">
				<Button variant="secondary" onclick={() => (open = false)}>
					{phase === 'locked' ? m['common.close']() : m['common.cancel']()}
				</Button>
			</div>
		{/if}
	</div>
</Modal>

{#snippet changeNotes()}
	<ul class="notes" aria-live="polite">
		{#each notes as note (note)}
			<li>{note}</li>
		{/each}
	</ul>
{/snippet}

<style>
	.bulk-edit {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
		overflow-wrap: anywhere;
	}

	.count,
	.hint,
	.problems p,
	.notes {
		margin: 0;
	}

	.hint,
	.notes {
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.notes {
		padding: 0;
		list-style: none;
	}

	.problems {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		color: var(--banto-danger);
	}

	.problems:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}

	.choices {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-4);
		min-width: 0;
		margin: 0;
		padding: 0;
		border: none;
	}

	.choices legend {
		padding: 0;
		margin-bottom: var(--banto-space-1);
	}

	.choice {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
		min-height: var(--banto-control-height);
	}

	@media (pointer: coarse) {
		.choice {
			min-height: 44px;
		}
	}

	.actions {
		display: flex;
		justify-content: flex-end;
	}
</style>
