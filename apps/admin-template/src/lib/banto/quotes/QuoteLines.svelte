<!--
	@component
	The line table of a quote (#1360): the form part of the `lines` extra key
	(`ExtraKeyFormProps`). Inputs in a table; rows are added, moved and removed
	with buttons (no drag). A narrow form (a phone, the list's drawer) stacks
	each row. The total is computed here for display; the server computes the
	stored one. `readOnly` (a role that may not save) shows the same table as
	text, without the inputs, the row buttons and "add a line".
-->
<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { ArrowDown, ArrowUp, Plus, Trash2 } from '@lucide/svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import type { ExtraKeyFormProps } from '#lib/resource/types.js';
	import {
		addRow,
		LINE_FIELDS,
		lineAmount,
		MAX_LINES,
		moveLineErrors,
		moveRow,
		numberText,
		parseLineError,
		parseNumberText,
		removeRow,
		rowsOf,
		setRowField,
		totalOf,
		type LineField,
		type LineValue
	} from './quoteLines';

	let { value, errors, disabled, readOnly = false, onChange }: ExtraKeyFormProps = $props();

	const id = $props.id();
	const rows = $derived(rowsOf(value));
	const full = $derived(rows.length >= MAX_LINES);

	// A new form has no `lines` at all. Removing every line it got goes back to
	// that, so the form is not left "changed" by an empty array.
	// svelte-ignore state_referenced_locally
	const startedWithout = value === undefined;

	// `{#each}` keys: the rows of a new quote have no id, and a key must not be
	// part of the saved value. The list follows the rows through move / remove.
	let keys: number[] = [];
	let nextKey = 0;
	const rowKeys = $derived.by(() => {
		while (keys.length < rows.length) keys.push(nextKey++);
		keys.length = rows.length;
		return [...keys];
	});

	const labels: Record<LineField, () => string> = {
		description: () => m['quotes.lineDescription'](),
		quantity: () => m['quotes.lineQuantity'](),
		unitPrice: () => m['quotes.lineUnitPrice']()
	};

	/** Errors that belong to no input shown here (`lines`, or a row that is not there). */
	const otherErrors = $derived(
		Object.entries(errors).filter(([name]) => {
			const at = parseLineError(name);
			return !at || at.index >= rows.length;
		})
	);

	let root: HTMLElement | undefined = $state();

	// Emptied first and filled a moment later, so the same text is read again.
	let announcement = $state('');
	let announceTimer: ReturnType<typeof setTimeout> | undefined;
	onDestroy(() => clearTimeout(announceTimer));
	function announce(text: string): void {
		clearTimeout(announceTimer);
		announcement = '';
		announceTimer = setTimeout(() => (announcement = text), 100);
	}

	function focus(selector: string): void {
		root?.querySelector<HTMLElement>(selector)?.focus();
	}

	function emit(next: LineValue[], nextErrors: Record<string, string>): void {
		onChange(next.length === 0 && startedWithout ? undefined : next, nextErrors);
	}

	/** The input's own error goes; the others stay. */
	function setField(index: number, field: LineField, next: number | string | null): void {
		const rest = { ...errors };
		delete rest[`lines.${index}.${field}`];
		emit(setRowField(rows, index, field, next), rest);
	}

	async function add(): Promise<void> {
		if (disabled || full) return;
		const index = rows.length;
		emit(
			addRow(rows),
			moveLineErrors(errors, (at) => at, false)
		);
		announce(m['quotes.addedLine']({ row: index + 1 }));
		await tick();
		focus(`[data-row="${index}"] [data-field-input="description"]`);
	}

	async function remove(index: number): Promise<void> {
		if (disabled) return;
		keys = removeRow(keys, index);
		const next = removeRow(rows, index);
		emit(
			next,
			moveLineErrors(errors, (at) => (at === index ? null : at > index ? at - 1 : at), false)
		);
		announce(m['quotes.removedLine']({ row: index + 1 }));
		await tick();
		if (next.length === 0) focus('[data-op="add"]');
		else focus(`[data-row="${Math.min(index, next.length - 1)}"] [data-op="remove"]`);
	}

	async function move(index: number, delta: -1 | 1): Promise<void> {
		const to = index + delta;
		if (disabled || to < 0 || to >= rows.length) return;
		keys = moveRow(keys, index, delta);
		emit(
			moveRow(rows, index, delta),
			moveLineErrors(errors, (at) => (at === index ? to : at === to ? index : at), true)
		);
		announce(m['quotes.movedLine']({ from: index + 1, to: to + 1 }));
		await tick();
		// The same button of the same row; at an edge it cannot be pressed, so the other one.
		const atEdge = delta === -1 ? to === 0 : to === rows.length - 1;
		const op = (delta === -1) !== atEdge ? 'up' : 'down';
		focus(`[data-row="${to}"] [data-op="${op}"]`);
	}

	/**
	 * Keeps a number input's text unless it means something else than the value,
	 * so typing ("007", "1.") is never rewritten under the caret.
	 */
	function numberInput(current: unknown) {
		return (input: HTMLInputElement) => {
			if (parseNumberText(input.value) !== (current ?? null)) input.value = numberText(current);
		};
	}

	/** The first input with an error; with only `lines` errors, "add a line" or the message. */
	export function focusError(): void {
		for (let index = 0; index < rows.length; index++) {
			const field = LINE_FIELDS.find((name) => errors[`lines.${index}.${name}`]);
			if (field) return focus(`[data-row="${index}"] [data-field-input="${field}"]`);
		}
		focus(disabled || full ? '[data-line-errors]' : '[data-op="add"]');
	}
</script>

{#snippet errorText(name: string)}
	{#if errors[name]}
		<p id="{id}-{name}" class="error">{errors[name]}</p>
	{/if}
{/snippet}

<div
	class="quote-lines"
	bind:this={root}
	role="group"
	aria-labelledby="{id}-title"
	data-testid="quote-lines"
>
	<p id="{id}-title" class="title">{m['quotes.lines']()}</p>

	{#if otherErrors.length > 0}
		<div id="{id}-errors" class="error" role="alert" tabindex="-1" data-line-errors>
			{#each otherErrors as [name, message] (name)}
				<p class="error">{message}</p>
			{/each}
		</div>
	{/if}

	<!-- Explicit roles: the narrow layout changes `display`, which would drop them. -->
	<!-- svelte-ignore a11y_no_redundant_roles -->
	<table role="table" aria-labelledby="{id}-title">
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<thead role="rowgroup">
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<tr role="row">
				<th scope="col" role="columnheader">{m['quotes.lineDescription']()}</th>
				<th scope="col" role="columnheader" class="num quantity">{m['quotes.lineQuantity']()}</th>
				<th scope="col" role="columnheader" class="num price">{m['quotes.lineUnitPrice']()}</th>
				<th scope="col" role="columnheader" class="num amount">{m['quotes.lineAmount']()}</th>
				{#if !readOnly}
					<th scope="col" role="columnheader" class="ops">{m['quotes.lineActions']()}</th>
				{/if}
			</tr>
		</thead>
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<tbody role="rowgroup">
			{#each rows as line, index (rowKeys[index])}
				{const row = $derived(index + 1)}
				<!-- svelte-ignore a11y_no_redundant_roles -->
				<tr role="row" class="line" data-row={index}>
					{#each LINE_FIELDS as field (field)}
						{const name = $derived(`lines.${index}.${field}`)}
						<td role="cell" class={[`cell-${field}`, { num: readOnly && field !== 'description' }]}>
							<span class="cell-label" aria-hidden="true">{labels[field]()}</span>
							{#if readOnly}
								<span class="value" data-field-value={field}>
									{field === 'description' ? (line.description ?? '') : numberText(line[field])}
								</span>
							{:else if field === 'description'}
								<input
									type="text"
									data-field-input={field}
									aria-label={m['quotes.rowField']({ row, field: labels[field]() })}
									aria-required="true"
									aria-invalid={!!errors[name]}
									aria-describedby={errors[name] ? `${id}-${name}` : undefined}
									value={line.description ?? ''}
									{disabled}
									oninput={(event) => setField(index, field, event.currentTarget.value)}
								/>
							{:else}
								<input
									type="text"
									inputmode="numeric"
									class="num"
									data-field-input={field}
									aria-label={m['quotes.rowField']({ row, field: labels[field]() })}
									aria-required="true"
									aria-invalid={!!errors[name]}
									aria-describedby={errors[name] ? `${id}-${name}` : undefined}
									{disabled}
									{@attach numberInput(line[field])}
									oninput={(event) =>
										setField(index, field, parseNumberText(event.currentTarget.value))}
								/>
							{/if}
							{@render errorText(name)}
						</td>
					{/each}
					<td role="cell" class="cell-amount num">
						<span class="cell-label" aria-hidden="true">{m['quotes.lineAmount']()}</span>
						<span class="value">¥{formatCount(lineAmount(line))}</span>
					</td>
					{#if !readOnly}
						<td role="cell" class="cell-ops">
							<div class="buttons">
								<button
									type="button"
									class="banto-btn banto-btn--secondary icon"
									data-op="up"
									aria-label={m['quotes.moveUp']({ row })}
									title={m['quotes.moveUp']({ row })}
									disabled={disabled || index === 0}
									onclick={() => void move(index, -1)}
								>
									<ArrowUp size={16} aria-hidden="true" />
								</button>
								<button
									type="button"
									class="banto-btn banto-btn--secondary icon"
									data-op="down"
									aria-label={m['quotes.moveDown']({ row })}
									title={m['quotes.moveDown']({ row })}
									disabled={disabled || index === rows.length - 1}
									onclick={() => void move(index, 1)}
								>
									<ArrowDown size={16} aria-hidden="true" />
								</button>
								<button
									type="button"
									class="banto-btn banto-btn--secondary icon"
									data-op="remove"
									aria-label={m['quotes.removeLine']({ row })}
									title={m['quotes.removeLine']({ row })}
									{disabled}
									onclick={() => void remove(index)}
								>
									<Trash2 size={16} aria-hidden="true" />
								</button>
							</div>
						</td>
					{/if}
				</tr>
			{:else}
				<!-- svelte-ignore a11y_no_redundant_roles -->
				<tr role="row">
					<td role="cell" colspan={readOnly ? 4 : 5} class="empty">{m['quotes.noLines']()}</td>
				</tr>
			{/each}
		</tbody>
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<tfoot role="rowgroup">
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<tr role="row" class="total">
				<th scope="row" role="rowheader" colspan="3">{m['quotes.fieldTotal']()}</th>
				<td role="cell" class="num" data-testid="quote-total">¥{formatCount(totalOf(value))}</td>
				{#if !readOnly}
					<td role="cell" class="spacer"></td>
				{/if}
			</tr>
		</tfoot>
	</table>

	{#if !readOnly}
		<div class="add">
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				data-op="add"
				aria-describedby={otherErrors.length > 0 ? `${id}-errors` : undefined}
				disabled={disabled || full}
				onclick={() => void add()}
			>
				<Plus size={16} aria-hidden="true" />
				{m['quotes.addLine']()}
			</button>
			{#if full}
				<span class="hint">{m['quotes.linesMax']({ max: MAX_LINES })}</span>
			{/if}
		</div>
	{/if}
	<div class="announcement" aria-live="polite" aria-atomic="true" data-testid="quote-lines-status">
		{announcement}
	</div>
</div>

<style>
	.quote-lines {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		min-width: 0;
		/* The layout follows this part's own width (the drawer is narrow on a wide screen). */
		container-type: inline-size;
	}

	p {
		margin: 0;
	}

	.title {
		font-size: var(--banto-font-size-lg);
		font-weight: 600;
		color: var(--banto-text);
	}

	table {
		width: 100%;
		border-collapse: collapse;
		table-layout: fixed;
	}

	th,
	td {
		padding: var(--banto-space-2) var(--banto-space-1);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: start;
		vertical-align: top;
	}

	th {
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		color: var(--banto-text-muted);
	}

	.num {
		text-align: end;
		font-variant-numeric: tabular-nums;
	}

	th.quantity {
		width: 5.5rem;
	}

	th.price {
		width: 7rem;
	}

	th.amount {
		width: 8rem;
	}

	th.ops {
		/* Three buttons, their gaps and the cell's padding. */
		width: calc(3 * var(--banto-control-height) + 4 * var(--banto-space-1));
		text-align: center;
	}

	.line .value,
	tbody .empty,
	tfoot th,
	tfoot td {
		line-height: var(--banto-control-height);
	}

	.value,
	tfoot td {
		overflow-wrap: anywhere;
	}

	.empty {
		color: var(--banto-text-muted);
		text-align: center;
	}

	tfoot th {
		text-align: end;
		color: var(--banto-text);
	}

	tfoot td {
		font-weight: 600;
		color: var(--banto-text);
	}

	input {
		width: 100%;
		min-width: 0;
		height: var(--banto-control-height);
		box-sizing: border-box;
		padding: 0 var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-md);
		background: transparent;
		color: var(--banto-text);
		font: inherit;
	}

	input[aria-invalid='true'] {
		border-color: var(--banto-danger);
	}

	input:focus-visible {
		outline: var(--banto-border-width-strong) solid transparent;
		outline-offset: var(--banto-border-width);
		box-shadow: var(--banto-focus-ring);
	}

	input:disabled {
		cursor: not-allowed;
		opacity: 0.5;
	}

	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: var(--banto-space-1);
	}

	.icon {
		width: var(--banto-control-height);
		flex: none;
		padding: 0;
	}

	.error {
		font-size: var(--banto-font-size-sm);
		color: var(--banto-danger);
		text-align: start;
	}

	.cell-label {
		display: none;
	}

	.add {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-3);
	}

	.hint {
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.announcement {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	/* Narrow: one line of the quote is one block, its cells stacked. */
	@container (max-width: 38rem) {
		table,
		tbody,
		tfoot,
		tr,
		td,
		th {
			display: block;
		}

		thead {
			position: absolute;
			inline-size: 1px;
			block-size: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}

		.line {
			display: grid;
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			gap: var(--banto-space-2);
			padding: var(--banto-space-3) 0;
			border-bottom: var(--banto-border-width) solid var(--banto-border);
		}

		.line td {
			padding: 0;
			border: 0;
		}

		.cell-description,
		.cell-ops {
			grid-column: 1 / -1;
		}

		.cell-label {
			display: block;
			font-size: var(--banto-font-size-sm);
			color: var(--banto-text-muted);
			text-align: start;
		}

		/* Text under its label (`readOnly`), not at the far end of the block. */
		.cell-quantity,
		.cell-unitPrice {
			text-align: start;
		}

		.cell-amount {
			grid-column: 1 / -1;
			display: flex;
			justify-content: space-between;
			align-items: center;
		}

		.cell-amount .value {
			min-width: 0;
		}

		.total {
			display: flex;
			justify-content: space-between;
			gap: var(--banto-space-3);
			border-bottom: var(--banto-border-width) solid var(--banto-border);
		}

		.total th,
		.total td {
			border: 0;
			padding-inline: 0;
		}

		.total .spacer {
			display: none;
		}
	}
</style>
