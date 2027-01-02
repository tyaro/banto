<!--
	@component
	The CSV import confirmation panel of `ResourceListPage` (spec M15 Phase C,
	ADR-0030 stage 5). Shows what the selected file would do - the column mapping
	(#1352), the required check,
	the rules (`csv.import.rules`; production builds too, #565), the create /
	update / error counts, the first rows (#218) and every row error - and runs
	or cancels it. The page owns the state (`csvImport.ts` builds it); this only
	renders it.
-->
<script lang="ts">
	import { tick } from 'svelte';
	import { ChevronDown, ChevronRight, TriangleAlert } from '@lucide/svelte';
	import { Button, StatusBadge } from '@banto/ui';
	import type { GridColumn } from '@banto/grid-svelte';
	import * as m from '#lib/paraglide/messages.js';
	import {
		canRunImport,
		csvColumnName,
		importRowKind,
		importStatusVariant,
		previewRows,
		type ImportPreviewState
	} from './csvImport';
	import {
		handPickedIdIndexes,
		isSharedLabel,
		isTargetTaken,
		targetColumns,
		type ImportSource,
		type ImportTarget
	} from './csvMapping';
	import type { ResourceRow } from './types';

	interface Props {
		preview: ImportPreviewState;
		/** The parsed file (samples and headers of the mapping table). */
		source: ImportSource;
		/** The column each CSV column fills. */
		assignment: ImportTarget[];
		mappingOpen: boolean;
		/** The assignment came from an earlier import of the same header. */
		remembered: boolean;
		/** The assignment differs from the automatic one, so it can be remembered. */
		rememberable: boolean;
		/** Remember it on this device if the import succeeds. */
		remember: boolean;
		/** Drop the remembered assignment, back to the automatic one. */
		onForget: () => void;
		/** The list's base columns: header labels for field names. */
		columns: GridColumn<ResourceRow>[];
		/** `csv.import.rules`. */
		rules: string;
		/** Fields of the preview table, after line / action / ID. */
		previewFields: string[];
		/** Right-aligned preview fields (schema `number`). */
		numeric: Set<string>;
		submitting: boolean;
		onToggleMapping: () => void;
		onAssign: (index: number, target: ImportTarget) => void;
		onRun: () => void;
		onCancel: () => void;
	}

	let {
		preview,
		source,
		assignment,
		mappingOpen,
		remembered,
		rememberable,
		remember = $bindable(),
		onForget,
		columns,
		rules,
		previewFields,
		numeric,
		submitting,
		onToggleMapping,
		onAssign,
		onRun,
		onCancel
	}: Props = $props();

	const SAMPLE_ROWS = 3;
	const mappingId = $props.id();
	const targets = $derived(targetColumns(columns));
	const mappingRows = $derived(
		source.header.flatMap((_, index) =>
			source.blank[index]
				? []
				: [
						{
							index,
							name: csvColumnName(source.header, index),
							samples: source.rows.slice(0, SAMPLE_ROWS).map((row) => row[index] ?? '')
						}
					]
		)
	);
	let toggleButton: HTMLButtonElement | undefined = $state();

	async function forget(): Promise<void> {
		onForget();
		// The button that was pressed is gone now.
		await tick();
		toggleButton?.focus();
	}

	/** Two fields with one label are told apart by their id. */
	function targetLabel(id: string): string {
		const label = columnLabel(id);
		return isSharedLabel(columns, label) ? `${label} (${id})` : label;
	}

	const handPickedIds = $derived(handPickedIdIndexes(source.header, assignment));
	// An ID picked by hand is never remembered (`csvMappingStore.ts`): say so while
	// a column is left out and none is the ID.
	const idForgotten = $derived(preview.ignoredHeaders.length > 0 && !assignment.includes('id'));
	// Fixed while an import runs and after a partial apply.
	const locked = $derived(submitting || preview.applied !== null);

	/** The "do not import" choice; a read-only match says why it is not a target. */
	function ignoreLabel(index: number): string {
		const readOnly = source.readonly[index];
		return readOnly === null
			? m['resource.importMappingIgnore']()
			: m['resource.importMappingReadonly']({ label: columnLabel(readOnly) });
	}

	const ERROR_LIST_LIMIT = 20;

	/** Column header label for a field / error `columnId`, falling back to the raw id. */
	function columnLabel(columnId: string): string {
		return columns.find((column) => column.id === columnId)?.header || columnId;
	}

	function joinLabels(labels: string[]): string {
		return labels.join(m['resource.listSeparator']());
	}

	/**
	 * `convertCsvRow`'s per-cell errors come in two shapes: a parse failure
	 * already embeds `"${column.header}: "`, a `column.validate` failure does
	 * not. Normalize both to `"label: message"` without doubling the label.
	 */
	function formatCsvError(columnId: string, message: string): string {
		const prefix = `${columnLabel(columnId)}: `;
		return message.startsWith(prefix) ? message : `${prefix}${message}`;
	}

	const variant = $derived(importStatusVariant(preview));
	const statusLabel = $derived.by((): string => {
		if (preview.missingRequired.length > 0) return m['resource.importMissingRequired']();
		if (preview.serverErrors && preview.serverErrors.length > 0)
			return m['resource.importFailedShort']();
		if (preview.rows.some((row) => row.errors.length > 0)) return m['resource.importNeedsReview']();
		return m['resource.importReady']();
	});
</script>

<section class="import-panel import-panel--{variant}">
	<header class="import-panel-header">
		<StatusBadge {variant} label={statusLabel} />
		<h3>{preview.fileName}</h3>
	</header>
	{#if preview.encoding === 'shift_jis'}
		<p class="panel-text muted">{m['resource.importShiftJis']()}</p>
	{/if}
	{#if remembered}
		<p class="panel-text muted">
			{m['resource.importMappingRemembered']()}
			{#if idForgotten}{m['resource.importMappingIdForgotten']()}{/if}
		</p>
		<p class="panel-text">
			<button
				type="button"
				class="banto-btn banto-btn--ghost"
				disabled={locked}
				onclick={() => void forget()}
			>
				{m['resource.importMappingForget']()}
			</button>
		</p>
	{/if}
	{#if preview.missingRequired.length > 0}
		<p class="panel-text">
			{m['resource.importMissingRequiredDetail']({
				columns: joinLabels(preview.missingRequired.map(columnLabel))
			})}
		</p>
	{/if}
	<div class="mapping">
		<button
			type="button"
			class="banto-btn banto-btn--ghost"
			bind:this={toggleButton}
			aria-expanded={mappingOpen}
			aria-controls={mappingId}
			onclick={onToggleMapping}
		>
			{#if mappingOpen}
				<ChevronDown size={16} aria-hidden="true" />
			{:else}
				<ChevronRight size={16} aria-hidden="true" />
			{/if}
			{m['resource.importMappingToggle']()}
		</button>
		<div id={mappingId}>
			{#if mappingOpen}
				<div class="mapping-table-wrap">
					<table class="mapping-table">
						<caption class="sr-only">{m['resource.importMappingCaption']()}</caption>
						<thead>
							<tr>
								<th scope="col">{m['resource.importMappingColumn']()}</th>
								<th scope="col">{m['resource.importMappingSample']()}</th>
								<th scope="col">{m['resource.importMappingTarget']()}</th>
							</tr>
						</thead>
						<tbody>
							{#each mappingRows as row (row.index)}
								<tr>
									<th scope="row">{row.name}</th>
									<td>
										<span class="cell-label" aria-hidden="true">
											{m['resource.importMappingSample']()}
										</span>
										{#each row.samples as sample, i (i)}
											<span class="sample">{sample === '' ? '—' : sample}</span>
										{/each}
									</td>
									<td>
										<span class="cell-label" aria-hidden="true">
											{m['resource.importMappingTarget']()}
										</span>
										<select
											class="banto-input"
											aria-label={m['resource.importMappingSelectLabel']({ column: row.name })}
											value={assignment[row.index] ?? ''}
											disabled={locked}
											onchange={(event) => onAssign(row.index, event.currentTarget.value || null)}
										>
											<option value="">{ignoreLabel(row.index)}</option>
											{#each targets as target (target.id)}
												<option
													value={target.id}
													disabled={isTargetTaken(assignment, row.index, target.id)}
												>
													{targetLabel(target.id)}
												</option>
											{/each}
										</select>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</div>
		{#if rememberable}
			<label class="remember">
				<input type="checkbox" bind:checked={remember} disabled={locked} />
				<span>{m['resource.importMappingRemember']()}</span>
			</label>
		{/if}
		<!-- Always there: a live region added together with its text may not be announced. -->
		<div role="status">
			{#if handPickedIds.length > 0}
				<p class="id-warning">
					<TriangleAlert size={16} aria-hidden="true" />
					<span>
						{m['resource.importMappingIdWarning']({
							column: joinLabels(handPickedIds.map((index) => csvColumnName(source.header, index)))
						})}
					</span>
				</p>
			{/if}
		</div>
	</div>
	{#if preview.missingRequired.length === 0}
		{const errorRows = $derived(preview.rows.filter((row) => row.errors.length > 0))}
		<p class="panel-text muted" data-testid="import-rules">{rules}</p>
		{const createCount = $derived(preview.rows.filter((row) => row.id === undefined).length)}
		{const updateCount = $derived(preview.rows.filter((row) => row.id !== undefined).length)}
		<p class="panel-text summary">
			{m['resource.importSummary']({
				create: createCount,
				update: updateCount,
				error: errorRows.length,
				total: preview.rows.length
			})}
		</p>
		{#if preview.ignoredHeaders.length > 0}
			<p class="panel-text muted">
				{m['resource.importIgnored']({ columns: joinLabels(preview.ignoredHeaders) })}
			</p>
		{/if}
		{#if preview.rows.length > 0}
			{const shown = $derived(previewRows(preview.rows))}
			<p class="panel-text muted">
				{m['resource.importPreviewShown']({ shown: shown.length, total: preview.rows.length })}
			</p>
			<div class="preview-table-wrap">
				<table class="preview-table">
					<caption class="sr-only">{m['resource.importPreviewCaption']()}</caption>
					<thead>
						<tr>
							<th scope="col">{m['resource.importPreviewLine']()}</th>
							<th scope="col">{m['resource.importPreviewKind']()}</th>
							<th scope="col">ID</th>
							{#each previewFields as field (field)}
								<th scope="col" class={numeric.has(field) ? 'num' : undefined}>
									{columnLabel(field)}
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each shown as row (row.csvLine)}
							<tr class={{ 'has-error': row.errors.length > 0 }}>
								<td>{row.csvLine}</td>
								<td>
									<span class="kind kind--{importRowKind(row)}">
										{importRowKind(row) === 'update'
											? m['resource.importKindUpdate']()
											: m['resource.importKindCreate']()}
									</span>
								</td>
								<td>{row.id ?? '—'}</td>
								{#each previewFields as field (field)}
									<td class={numeric.has(field) ? 'num' : undefined}>
										{row.values[field] ?? '—'}
									</td>
								{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if updateCount > 0}
				<p class="panel-text muted">
					{m['resource.importUpdateNote']({
						count: updateCount,
						columns: joinLabels(preview.writtenFields.map(columnLabel))
					})}
				</p>
			{/if}
		{/if}
		{#if errorRows.length > 0}
			<ul class="error-list">
				{#each errorRows.slice(0, ERROR_LIST_LIMIT) as row (row.csvLine)}
					<li>
						{m['resource.importErrorLine']({
							line: row.csvLine,
							message: row.errors.map((e) => formatCsvError(e.columnId, e.message)).join(' / ')
						})}
					</li>
				{/each}
			</ul>
			{#if errorRows.length > ERROR_LIST_LIMIT}
				<p class="panel-text muted">
					{m['resource.importMore']({ count: errorRows.length - ERROR_LIST_LIMIT })}
				</p>
			{/if}
		{/if}
		{#if preview.serverErrors}
			<p class="panel-text">
				{preview.applied
					? m['resource.importServerPartial'](preview.applied)
					: m['resource.importServerRollback']()}
			</p>
			<ul class="error-list">
				{#each preview.serverErrors.slice(0, ERROR_LIST_LIMIT) as serverError, i (i)}
					<li>
						{m['resource.importErrorLine']({
							line: preview.rows[serverError.row]?.csvLine ?? serverError.row + 2,
							message: serverError.message
						})}
					</li>
				{/each}
			</ul>
			{#if preview.serverErrors.length > ERROR_LIST_LIMIT}
				<p class="panel-text muted">
					{m['resource.importMore']({ count: preview.serverErrors.length - ERROR_LIST_LIMIT })}
				</p>
			{/if}
		{/if}
	{/if}
	<div class="actions">
		<Button
			variant="primary"
			onclick={onRun}
			loading={submitting}
			disabled={!canRunImport(preview)}
		>
			{m['resource.importRun']()}
		</Button>
		<button
			type="button"
			class="banto-btn banto-btn--ghost"
			onclick={onCancel}
			disabled={submitting}
		>
			{preview.applied ? m['common.close']() : m['common.cancel']()}
		</button>
	</div>
</section>

<style>
	/* CSV import result panel (design.md §Phase 4): success/warning/danger
	   distinguishable via the tint token pairs, StatusBadge carries the
	   variant icon so the state never depends on color alone. */
	.import-panel {
		flex: 0 0 auto;
		margin: 0 0 var(--banto-space-3);
		padding: var(--banto-space-3) var(--banto-space-4);
		border-radius: var(--banto-radius-lg);
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
	}

	.import-panel--success {
		background: var(--banto-success-tint);
		border-color: transparent;
	}

	.import-panel--warning {
		background: var(--banto-warning-tint);
		border-color: transparent;
	}

	.import-panel--danger {
		background: var(--banto-danger-tint);
		border-color: transparent;
	}

	.import-panel-header {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
		margin: 0 0 var(--banto-space-2);
	}

	/* "必須列が不足しています" at 200% text is wider than a phone: let it wrap. */
	.import-panel-header :global(.status-badge) {
		white-space: normal;
	}

	.import-panel-header h3 {
		margin: 0;
		overflow-wrap: anywhere;
		font-size: var(--banto-font-size-md);
		color: var(--banto-text-muted);
	}

	.panel-text {
		margin: 0 0 var(--banto-space-2);
		font-size: var(--banto-font-size-md);
	}

	.panel-text.summary {
		font-weight: 600;
	}

	.panel-text.muted {
		color: var(--banto-text-muted);
	}

	.import-panel--success .panel-text {
		color: var(--banto-success-tint-text);
	}

	.import-panel--warning .panel-text {
		color: var(--banto-warning-tint-text);
	}

	.import-panel--danger .panel-text {
		color: var(--banto-danger-tint-text);
	}

	.error-list {
		margin: 0 0 var(--banto-space-2);
		padding-left: var(--banto-space-5);
		max-height: 220px;
		overflow-y: auto;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
	}

	.error-list li {
		margin-bottom: var(--banto-space-1);
	}

	.mapping {
		margin: 0 0 var(--banto-space-2);
		container-type: inline-size;
	}

	/* Scrolls inside its own box, so a file with many columns does not push the
	   list away. */
	.mapping-table-wrap {
		margin: var(--banto-space-2) 0;
		max-height: 40vh;
		overflow: auto;
	}

	.remember {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-2);
		margin: 0 0 var(--banto-space-2);
		color: var(--banto-text);
		font-size: var(--banto-font-size-md);
	}

	/* Its own tint: the panel around it may be the green "ready" one. */
	.id-warning {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-2);
		margin: 0;
		padding: var(--banto-space-2) var(--banto-space-3);
		border: var(--banto-border-width) solid currentColor;
		border-radius: var(--banto-radius-md);
		background: var(--banto-warning-tint);
		color: var(--banto-warning-tint-text);
		font-size: var(--banto-font-size-md);
		font-weight: 600;
	}

	.id-warning :global(svg) {
		flex: none;
	}

	.mapping-table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
		background: var(--banto-surface);
	}

	.mapping-table th,
	.mapping-table td {
		padding: var(--banto-space-1) var(--banto-space-2);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: left;
		vertical-align: top;
		overflow-wrap: anywhere;
	}

	.mapping-table select {
		width: 100%;
		min-width: 0;
	}

	.sample {
		display: block;
		max-width: 24ch;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.cell-label {
		display: none;
		color: var(--banto-text-muted);
	}

	/* Narrow panel or large text (rem): one CSV column per block, so the select
	   is never off to the side. */
	@container (max-width: 36rem) {
		.mapping-table,
		.mapping-table tbody,
		.mapping-table tr,
		.mapping-table th,
		.mapping-table td {
			display: block;
		}

		.mapping-table thead {
			display: none;
		}

		.mapping-table th,
		.mapping-table td {
			border-bottom: 0;
		}

		.mapping-table tr {
			border-bottom: var(--banto-border-width) solid var(--banto-border);
		}

		.sample {
			max-width: 100%;
		}

		.cell-label {
			display: block;
		}
	}

	.preview-table-wrap {
		margin: 0 0 var(--banto-space-2);
		overflow-x: auto;
	}

	.preview-table {
		border-collapse: collapse;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text);
		background: var(--banto-surface);
	}

	.preview-table th,
	.preview-table td {
		padding: var(--banto-space-1) var(--banto-space-2);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: left;
		white-space: nowrap;
	}

	.preview-table .num {
		text-align: right;
	}

	.preview-table tr.has-error td {
		background: var(--banto-danger-tint);
	}

	/* 新規/更新は文字ラベル + 枠線の形（更新は破線）で区別し、色だけに依存しない。 */
	.kind {
		display: inline-block;
		padding: 0 var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		font-weight: 600;
	}

	.kind--update {
		border-style: dashed;
	}

	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		padding: 0;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-3);
	}
</style>
