<!--
	@component
	The confirmation of a CSV import on the message-overrides edit screen
	(Issue #1266, ADR-0044 decision 8): what the chosen file would change, the
	lines that cannot be imported, and the buttons to save or to leave. The page
	owns the file and the save; `messageOverridesCsv.ts` builds the plan; this
	only shows it. Every text is under `messageOverrides.`.
-->
<script lang="ts">
	import { onMount, tick } from 'svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { formatLocale } from '#lib/banto/displayLanguage.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import type { MessageOverrideProblem } from '#lib/banto/messageOverridesCheck.js';
	import {
		canSaveImport,
		type CsvFileProblem,
		type CsvImportResult,
		type CsvLimit,
		type CsvRowIssue
	} from '#lib/banto/messageOverridesCsv.js';

	interface Props {
		fileName: string;
		result: CsvImportResult;
		saving: boolean;
		/** The screen cannot save at all (its version is not the server's): said above this panel. */
		blocked: boolean;
		/** The server's refusal of the save, or what else went wrong. */
		failure: { summary: string; details: string[] } | null;
		/** The reasons of a refused text in the display language (the page's, shared with the editor). */
		problemLines: (problem: MessageOverrideProblem, text: string) => string[];
		onSave: () => void;
		onClose: () => void;
	}

	let { fileName, result, saving, blocked, failure, problemLines, onSave, onClose }: Props =
		$props();

	/** Long lists show their start; the rest is counted, and shown a part at a time. */
	const LIST_LIMIT = 50;
	const LIST_STEP = 200;
	let shownIssues = $state(LIST_LIMIT);
	let shownChanges = $state(LIST_LIMIT);
	let panel = $state<HTMLElement | null>(null);

	/** Shows the next part of a list and goes to its first line (the button may be gone after it). */
	async function showMore(list: 'error' | 'change'): Promise<void> {
		const first = list === 'error' ? shownIssues : shownChanges;
		if (list === 'error') shownIssues += LIST_STEP;
		else shownChanges += LIST_STEP;
		await tick();
		panel
			?.querySelectorAll<HTMLElement>(`[data-testid="overrides-csv-${list}"]`)
			.item(first)
			?.focus();
	}

	let heading = $state<HTMLHeadingElement | null>(null);
	// The panel takes the place of the list: a keyboard or screen reader user starts at its heading.
	onMount(() => heading?.focus());

	const megabytes = (bytes: number): string =>
		(bytes / 1_000_000).toLocaleString(formatLocale(), {
			minimumFractionDigits: 1,
			maximumFractionDigits: 1
		});

	function stopText(stop: CsvFileProblem): string {
		switch (stop.code) {
			case 'file_too_large':
				return m['messageOverrides.csvStopFileTooLarge']({
					size: megabytes(stop.bytes),
					max: megabytes(stop.max)
				});
			case 'not_utf8':
				return m['messageOverrides.csvStopNotUtf8']();
			case 'empty':
				return m['messageOverrides.csvStopEmpty']();
			case 'unclosed_quote':
				return m['messageOverrides.csvStopUnclosedQuote']({ line: formatCount(stop.line) });
			case 'missing_columns':
				return m['messageOverrides.csvStopMissingColumns']({ columns: stop.columns.join(', ') });
			case 'duplicate_columns':
				return m['messageOverrides.csvStopDuplicateColumns']({ columns: stop.columns.join(', ') });
		}
	}

	function limitText(limit: CsvLimit): string {
		return limit.code === 'too_many'
			? m['messageOverrides.csvLimitTooMany']({
					max: formatCount(limit.max),
					count: formatCount(limit.count)
				})
			: m['messageOverrides.csvLimitTooLarge']({
					size: megabytes(limit.bytes),
					max: megabytes(limit.max)
				});
	}

	function issueText(issue: CsvRowIssue): string {
		const { problem } = issue;
		let reasons: string[];
		if (problem.code === 'column_count') {
			reasons = [
				m['messageOverrides.csvProblemColumnCount']({
					expected: formatCount(problem.expected),
					found: formatCount(problem.found)
				})
			];
		} else if (problem.code === 'bad_quote') {
			reasons = [m['messageOverrides.csvProblemBadQuote']()];
		} else {
			reasons = problemLines(problem, issue.text);
		}
		return m['messageOverrides.csvErrorLine']({
			line: formatCount(issue.line),
			locale: issue.locale,
			key: issue.key,
			reason: reasons.join(' ')
		});
	}

	const plan = $derived(result.plan);
	const canSave = $derived(plan !== null && canSaveImport(plan) && !blocked && !saving);
</script>

{#snippet more(list: 'error' | 'change', hidden: number)}
	<div class="more">
		<span data-testid="overrides-csv-{list}s-more">
			{m['messageOverrides.csvMore']({ count: formatCount(hidden) })}
		</span>
		<button
			type="button"
			class="banto-btn banto-btn--secondary"
			data-testid="overrides-csv-{list}s-show"
			onclick={() => void showMore(list)}
		>
			{list === 'error'
				? m['messageOverrides.csvShowMoreErrors']({
						count: formatCount(Math.min(hidden, LIST_STEP))
					})
				: m['messageOverrides.csvShowMoreChanges']({
						count: formatCount(Math.min(hidden, LIST_STEP))
					})}
		</button>
	</div>
{/snippet}

<section
	class="panel"
	bind:this={panel}
	aria-labelledby="overrides-csv-heading"
	data-testid="overrides-csv-panel"
>
	<h2 id="overrides-csv-heading" tabindex="-1" bind:this={heading}>
		{m['messageOverrides.csvHeading']()}
	</h2>
	<p class="file" data-testid="overrides-csv-file">
		{m['messageOverrides.csvFile']({ name: fileName })}
	</p>

	{#if result.stop !== null}
		<p class="banner banner--danger" role="alert" data-testid="overrides-csv-stop">
			{stopText(result.stop)}
		</p>
	{:else if plan !== null}
		<p class="muted">{m['messageOverrides.csvIntro']()}</p>
		<ul class="summary" data-testid="overrides-csv-summary">
			<li>{m['messageOverrides.csvSummaryNew']({ count: formatCount(plan.created) })}</li>
			<li>{m['messageOverrides.csvSummaryRewrite']({ count: formatCount(plan.rewritten) })}</li>
			<li>{m['messageOverrides.csvSummaryUnchanged']({ count: formatCount(plan.unchanged) })}</li>
			<li class={{ bad: plan.issues.length > 0 }}>
				{m['messageOverrides.csvSummaryErrors']({ count: formatCount(plan.issues.length) })}
			</li>
		</ul>

		{#if plan.keptOverrides > 0}
			<p class="note" data-testid="overrides-csv-kept">
				{m['messageOverrides.csvKeptOverrides']({ count: formatCount(plan.keptOverrides) })}
			</p>
		{/if}
		{#if plan.standardChanged > 0}
			<p class="note note--warning" data-testid="overrides-csv-standard-changed">
				{m['messageOverrides.csvStandardChanged']({ count: formatCount(plan.standardChanged) })}
			</p>
		{/if}
		{#if plan.ignoredColumns.length > 0}
			<p class="note" data-testid="overrides-csv-ignored">
				{m['messageOverrides.csvIgnoredColumns']({ columns: plan.ignoredColumns.join(', ') })}
			</p>
		{/if}

		{#if plan.issues.length > 0}
			<div class="banner banner--danger" data-testid="overrides-csv-errors">
				<p role="alert">{m['messageOverrides.csvHasErrors']()}</p>
				<h3>
					{m['messageOverrides.csvErrorsHeading']({ count: formatCount(plan.issues.length) })}
				</h3>
				<ul>
					{#each plan.issues.slice(0, shownIssues) as issue (issue.line)}
						<li tabindex="-1" data-testid="overrides-csv-error">{issueText(issue)}</li>
					{/each}
				</ul>
				{#if plan.issues.length > shownIssues}
					{@render more('error', plan.issues.length - shownIssues)}
				{/if}
			</div>
		{/if}
		{#if plan.limit !== null}
			<p class="banner banner--danger" role="alert" data-testid="overrides-csv-limit">
				{limitText(plan.limit)}
			</p>
		{/if}

		{#if plan.changes.length === 0}
			{#if plan.issues.length === 0}
				<p class="muted" data-testid="overrides-csv-nothing">
					{m['messageOverrides.csvNothing']()}
				</p>
			{/if}
		{:else}
			<h3>
				{m['messageOverrides.csvChangesHeading']({ count: formatCount(plan.changes.length) })}
			</h3>
			<ul class="changes">
				{#each plan.changes.slice(0, shownChanges) as change (change.line)}
					<li tabindex="-1" data-testid="overrides-csv-change">
						<p class="where">
							<span>{m['messageOverrides.csvChangeLine']({ line: formatCount(change.line) })}</span>
							<span>{change.locale}</span>
							<span class="key">{change.key}</span>
							<span class="kind">
								{change.kind === 'new'
									? m['messageOverrides.csvKindNew']()
									: m['messageOverrides.csvKindRewrite']()}
							</span>
						</p>
						<dl>
							<dt>{m['messageOverrides.csvBefore']()}</dt>
							<dd class="text">{change.before}</dd>
							<dt>{m['messageOverrides.csvAfter']()}</dt>
							<dd class="text after">{change.after}</dd>
						</dl>
					</li>
				{/each}
			</ul>
			{#if plan.changes.length > shownChanges}
				{@render more('change', plan.changes.length - shownChanges)}
			{/if}
		{/if}
	{/if}

	{#if failure !== null}
		<div class="banner banner--danger" role="alert" data-testid="overrides-csv-failure">
			<p><strong>{failure.summary}</strong></p>
			<ul>
				{#each failure.details.slice(0, LIST_LIMIT) as detail, i (i)}
					<li>{m['messageOverrides.serverDetail']({ detail })}</li>
				{/each}
			</ul>
		</div>
	{/if}

	<div class="actions">
		{#if plan !== null && plan.entries.length > 0}
			<button
				type="button"
				class="banto-btn banto-btn--primary"
				disabled={!canSave}
				data-testid="overrides-csv-save"
				onclick={onSave}
			>
				{saving
					? m['messageOverrides.saving']()
					: m['messageOverrides.csvSave']({ count: formatCount(plan.entries.length) })}
			</button>
		{/if}
		<button
			type="button"
			class="banto-btn banto-btn--secondary"
			disabled={saving}
			data-testid="overrides-csv-close"
			onclick={onClose}
		>
			{plan !== null && plan.entries.length > 0
				? m['messageOverrides.cancel']()
				: m['messageOverrides.csvClose']()}
		</button>
	</div>
</section>

<style>
	.panel {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		min-width: 0;
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-top: 3px solid var(--banto-primary);
		border-radius: var(--banto-radius-lg);
		box-shadow: var(--banto-shadow-sm);
		padding: var(--banto-space-4) var(--banto-space-5);
		font-size: var(--banto-font-size-md);
		overflow-wrap: anywhere;
	}

	h2,
	h3,
	p,
	ul,
	dl {
		margin: 0;
	}

	h2 {
		font-size: var(--banto-font-size-md);
	}

	h2:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: 2px;
	}

	h3 {
		font-size: var(--banto-font-size-md);
	}

	.muted,
	.file {
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.summary {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-4);
		padding: 0;
		list-style: none;
		font-weight: 600;
	}

	.summary .bad {
		color: var(--banto-danger-tint-text);
	}

	.note {
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-border);
		border-radius: var(--banto-radius-sm);
	}

	.note--warning {
		border-left-color: var(--banto-warning-solid);
		background: var(--banto-warning-tint);
		color: var(--banto-warning-tint-text);
	}

	.banner {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-danger-solid);
		border-radius: var(--banto-radius-sm);
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
	}

	.banner ul {
		padding-inline-start: 1.25em;
	}

	.changes {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		padding: 0;
		list-style: none;
	}

	.changes li {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
		padding: var(--banto-space-2) var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-sm);
	}

	/* Not a flex box: it would drop the spaces between the parts, and a screen reader reads the line as one word. */
	.where {
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.where span:not(:last-child) {
		margin-inline-end: var(--banto-space-2);
	}

	.where .key {
		font-family: var(--banto-font-mono, monospace);
		color: var(--banto-text);
	}

	dl {
		display: grid;
		grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
		gap: var(--banto-space-1) var(--banto-space-4);
	}

	dt {
		color: var(--banto-text-muted);
	}

	dd {
		margin: 0;
		min-width: 0;
	}

	dd.text {
		white-space: pre-wrap;
	}

	dd.after {
		font-weight: 600;
	}

	li:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: 2px;
	}

	.more,
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2) var(--banto-space-3);
	}

	.more .banto-btn,
	.actions .banto-btn {
		max-width: 100%;
		white-space: normal;
	}

	@media (max-width: 40rem) {
		.panel {
			padding: var(--banto-space-3);
		}

		dl {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
