<!--
	@component
	Issue #638: the dialog of a save refused by the optimistic lock. It lists the
	fields the other person changed - their value next to this form's - and asks
	which to keep: "take theirs" (the form takes their record, nothing is sent),
	"overwrite with mine" (re-send this form's values) or "choose per field"
	(a radio per field, then re-send). Cancel / Esc / × keeps the draft.

	It only draws `conflicts` (`conflict.ts` computes them) and reports the
	answer; the host (`ResourceDetail`) re-sends. The table reuses the audit
	diff's field labels and value formatting (`auditChanges.ts`) and its look;
	the radios are why it is not `AuditChanges` itself.

	A key outside the schema (`extraKeys`, #1360) is one row like a field, taken
	or kept as a whole: the definition names it (`label`), says its value in one
	line (`summary`) and, with `detail`, draws both values under the row
	("compare the contents" - two values can have the same summary).

	Messages are `resource.conflict*` (the display preset keeps `resource.*`).
-->
<script lang="ts">
	import { Modal } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { auditFieldLabel, formatAuditValue } from './auditChanges';
	import { defaultConflictChoices, type ConflictChoice, type ConflictField } from './conflict';
	import type { ResourceExtraKey } from './types';

	interface Props {
		open: boolean;
		/** The resource name, for the field labels. */
		resource: string;
		conflicts: ConflictField[];
		/** #1360: the definition's keys outside the schema (how their rows are named and drawn). */
		extraKeys?: readonly Pick<ResourceExtraKey, 'key' | 'label' | 'summary' | 'detail'>[];
		/** A re-send is in flight: the actions wait. */
		busy?: boolean;
		onTakeTheirs: () => void;
		onOverwrite: () => void;
		onSaveChoices: (choices: Record<string, ConflictChoice>) => void;
		onCancel: () => void;
	}

	let {
		open,
		resource,
		conflicts,
		extraKeys = [],
		busy = false,
		onTakeTheirs,
		onOverwrite,
		onSaveChoices,
		onCancel
	}: Props = $props();

	let choosing = $state(false);
	let choices: Record<string, ConflictChoice> = $state({});

	// Every new set of conflicts (a dialog opened, or reopened after a re-send
	// conflicted again) starts from the summary and the default choices.
	$effect.pre(() => {
		const next = conflicts;
		choosing = false;
		choices = defaultConflictChoices(next);
	});

	const overlayMessages = { overlayClose: () => m['common.close']() };

	function requestClose(): boolean {
		return !busy;
	}

	function extraOf(field: string) {
		return extraKeys.find((extra) => extra.key === field);
	}

	function labelOf(field: string): string {
		return extraOf(field)?.label() ?? auditFieldLabel(resource, field);
	}

	function textOf(field: string, value: unknown): string {
		const extra = extraOf(field);
		return extra ? extra.summary(value) : formatAuditValue(value);
	}
</script>

<Modal
	{open}
	title={m['resource.conflictTitle']()}
	width="40rem"
	messages={overlayMessages}
	onRequestClose={requestClose}
	onclose={onCancel}
>
	<p class="body">
		{choosing ? m['resource.conflictChooseHint']() : m['resource.conflictBody']()}
	</p>
	<div class="table-wrap">
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<table data-testid="conflict-changes" role="table">
			<caption class="sr-only">{m['resource.conflictCaption']()}</caption>
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<thead role="rowgroup">
				<!-- svelte-ignore a11y_no_redundant_roles -->
				<tr role="row">
					<th scope="col" role="columnheader">{m['resource.changesColField']()}</th>
					<th scope="col" role="columnheader">{m['resource.conflictColTheirs']()}</th>
					<th scope="col" role="columnheader">{m['resource.conflictColMine']()}</th>
				</tr>
			</thead>
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<tbody role="rowgroup">
				{#each conflicts as conflict (conflict.field)}
					{const label = $derived(labelOf(conflict.field))}
					{const Detail = $derived(extraOf(conflict.field)?.detail)}
					<!-- svelte-ignore a11y_no_redundant_roles -->
					<tr role="row">
						<th scope="row" role="rowheader">{label}</th>
						{#if choosing}
							<td role="cell">
								<span class="cell-label">{m['resource.conflictColTheirs']()}</span>
								<label class="pick">
									<input
										type="radio"
										name="conflict-{conflict.field}"
										value="theirs"
										aria-label={m['resource.conflictPickTheirs']({ field: label })}
										bind:group={choices[conflict.field]}
									/>
									<span>{textOf(conflict.field, conflict.theirs)}</span>
								</label>
							</td>
							<td role="cell">
								<span class="cell-label">{m['resource.conflictColMine']()}</span>
								<label class="pick">
									<input
										type="radio"
										name="conflict-{conflict.field}"
										value="mine"
										aria-label={m['resource.conflictPickMine']({ field: label })}
										bind:group={choices[conflict.field]}
									/>
									<span>{textOf(conflict.field, conflict.mine)}</span>
								</label>
							</td>
						{:else}
							<td role="cell">
								<span class="cell-label">{m['resource.conflictColTheirs']()}</span>
								{textOf(conflict.field, conflict.theirs)}
							</td>
							<td role="cell">
								<span class="cell-label">{m['resource.conflictColMine']()}</span>
								{textOf(conflict.field, conflict.mine)}
								{#if !conflict.mineChanged}
									<span class="muted">{m['resource.conflictMineUnchanged']()}</span>
								{/if}
							</td>
						{/if}
					</tr>
					{#if Detail}
						<!-- svelte-ignore a11y_no_redundant_roles -->
						<tr role="row">
							<td role="cell" colspan="3">
								<details>
									<summary>{m['resource.conflictCompare']({ field: label })}</summary>
									<div class="compare">
										<div role="group" aria-label={m['resource.conflictColTheirs']()}>
											<p class="compare-title">{m['resource.conflictColTheirs']()}</p>
											<Detail value={conflict.theirs} />
										</div>
										<div role="group" aria-label={m['resource.conflictColMine']()}>
											<p class="compare-title">{m['resource.conflictColMine']()}</p>
											<Detail value={conflict.mine} />
										</div>
									</div>
								</details>
							</td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
	<div class="actions">
		{#if choosing}
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				disabled={busy}
				onclick={() => (choosing = false)}
			>
				{m['resource.conflictBack']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--primary"
				disabled={busy}
				onclick={() => onSaveChoices({ ...choices })}
			>
				{m['resource.conflictSaveChoices']()}
			</button>
		{:else}
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				disabled={busy}
				onclick={onCancel}
			>
				{m['common.cancel']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				disabled={busy}
				onclick={() => (choosing = true)}
			>
				{m['resource.conflictChoose']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--danger"
				disabled={busy}
				onclick={onOverwrite}
			>
				{m['resource.conflictOverwrite']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--primary"
				disabled={busy}
				onclick={onTakeTheirs}
			>
				{m['resource.conflictTakeTheirs']()}
			</button>
		{/if}
	</div>
</Modal>

<style>
	.body {
		margin: 0 0 var(--banto-space-4);
		color: var(--banto-text);
		text-wrap: pretty;
	}

	.table-wrap {
		overflow-x: auto;
		margin-bottom: var(--banto-space-4);
	}

	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--banto-font-size-sm);
	}

	th,
	td {
		text-align: start;
		padding: var(--banto-space-2) var(--banto-space-3);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		overflow-wrap: anywhere;
	}

	thead th {
		color: var(--banto-text-muted);
		font-weight: 600;
	}

	tbody th {
		font-weight: 600;
	}

	@media (min-width: 481px) {
		tbody th {
			white-space: nowrap;
		}
	}

	/* The per-cell column name is only for the stacked narrow layout; on the
	   wide table the column header says it (display:none keeps it out of the
	   accessibility tree too). */
	.cell-label {
		display: none;
	}

	.muted {
		color: var(--banto-text-muted);
	}

	summary {
		cursor: pointer;
	}

	.compare {
		display: grid;
		gap: var(--banto-space-3);
		margin-top: var(--banto-space-2);
	}

	.compare-title {
		margin: 0 0 var(--banto-space-1);
		color: var(--banto-text-muted);
		font-weight: 600;
	}

	.pick {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
		cursor: pointer;
	}

	/* Narrow viewport / large text (WCAG 1.4.10, #1044): the three columns do not
	   fit, so each field becomes a block - the field name, then "their value" and
	   "your value" one under the other, each led by its column name. */
	@media (max-width: 480px) {
		.table-wrap {
			overflow-x: visible;
		}

		table,
		tbody,
		tr,
		th,
		td {
			display: block;
		}

		thead {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}

		tr {
			border-bottom: var(--banto-border-width) solid var(--banto-border);
			padding-block: var(--banto-space-1);
		}

		th,
		td {
			border-bottom: none;
		}

		.cell-label {
			display: block;
			color: var(--banto-text-muted);
			font-weight: 600;
		}
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--banto-space-2);
	}
</style>
