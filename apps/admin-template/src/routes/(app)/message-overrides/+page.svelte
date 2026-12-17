<script lang="ts">
	/**
	 * The edit screen of the runtime message overrides (Issue #1266, ADR-0044
	 * decisions 6 to 9). `admin` only, and only where there is something to edit
	 * (`+page.ts`).
	 *
	 * - The list is this build's standard texts (`standardMessages.ts`) joined
	 *   with the rows the server stores (`messageOverridesRows.ts`). A stored
	 *   row the build has no key for is listed too, so it can be reset.
	 * - A text is checked here before it is sent (`messageOverridesCheck.ts`),
	 *   so the reason shows in the display language; the server checks again
	 *   and its answer is shown as it is when it still refuses.
	 * - Every text of this screen is under `messageOverrides.` - the prefix the
	 *   server keeps out of the overrides, so this screen always reads the same.
	 * - Nothing changes on the open page: a saved text shows after a reload.
	 * - The lines on the screen can be written to a CSV file, and a CSV file can
	 *   be imported after a confirmation (`messageOverridesCsv.ts`,
	 *   `CsvImportPanel.svelte`): decision 8.
	 */
	import { onDestroy, tick, untrack } from 'svelte';
	import { BantoGrid, csvFilename, type GridColumn } from '@banto/grid-svelte';
	import { isProviderError } from '@banto/admin-core';
	import { UnsavedChangesNotice } from '@banto/forms';
	import { PageHeader, SegmentedControl, StatusBadge, type StatusBadgeVariant } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { formatLocale } from '#lib/banto/displayLanguage.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { formatCount, gridMessages } from '#lib/banto/i18n.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { guardUnsavedChanges } from '#lib/unsavedChanges.js';
	import { BUILD_FINGERPRINT } from '#lib/banto/messageOverrides.js';
	import { standardMessagesTab } from '#lib/banto/messageOverridesLoader.js';
	import {
		listMessageOverrides,
		resetMessageOverride,
		resetMessageOverridesLocale,
		saveMessageOverrides
	} from '#lib/banto/messageOverridesAdmin.js';
	import {
		MAX_OVERRIDE_TEXT_CHARS,
		countChars,
		problemOf,
		type MessageOverrideProblem
	} from '#lib/banto/messageOverridesCheck.js';
	import {
		buildEditorRows,
		countEditorRows,
		editorLocales,
		entryOf,
		filterEditorRows,
		needsAttention,
		type EditorFilter,
		type EditorRow,
		type EditorRowStatus,
		type MessageOverrideList,
		type StandardCatalog
	} from '#lib/banto/messageOverridesRows.js';
	import {
		MAX_CSV_FILE_BYTES,
		canSaveImport,
		decodeCsvFile,
		overridesToCsv,
		planCsvImport,
		type CsvFileProblem,
		type CsvImportResult
	} from '#lib/banto/messageOverridesCsv.js';
	import { loadStandardCatalog } from './standardMessages.js';
	import CsvImportPanel from './CsvImportPanel.svelte';
	import { saveCsvFile } from './csvFile.js';

	const uid = $props.id();
	const standardTab = standardMessagesTab();

	let catalog = $state.raw<StandardCatalog | null>(null);
	let list = $state.raw<MessageOverrideList | null>(null);
	let loading = $state(true);
	let loadError = $state<string | null>(null);

	// The language being edited; starts as the display language.
	let locale = $state<string>(getLocale());
	let search = $state('');
	let filter = $state<EditorFilter>('all');
	let selectedKey = $state<string | null>(null);
	let draft = $state('');
	let busy = $state<'save' | 'reset' | 'export' | 'read' | 'import' | null>(null);
	/** The outcome of the last save / reset: shown until the next action. */
	let done = $state<string | null>(null);
	let failure = $state<{ summary: string; details: string[] } | null>(null);
	/** The outcome of the last export (it changes nothing, so it has no "reload" to offer). */
	let exported = $state<{ ok: boolean; text: string } | null>(null);
	/** The CSV file being confirmed: its text, or why it cannot be read. While set, the confirmation takes the list's place. */
	let importFile = $state.raw<{
		name: string;
		text: string | null;
		stop: CsvFileProblem | null;
	} | null>(null);
	/** The last save was an import: its outcome shows above the list, where its button was. */
	let outcomeOnTop = $state(false);
	let fileInput = $state<HTMLInputElement | null>(null);
	let importButton = $state<HTMLButtonElement | null>(null);
	let searchInput = $state<HTMLInputElement | null>(null);
	let textInput = $state<HTMLTextAreaElement | null>(null);
	/**
	 * What a screen reader hears (NVDA): the region that shows it is always in
	 * the page, because one that appears with its text already in it is not read.
	 */
	let announcement = $state('');

	/** The server refused a save because it is of another version: it was updated while this page was open. */
	let outdated = $state(false);

	let alive = true;
	onDestroy(() => (alive = false));

	const statusLabels: Record<EditorRowStatus, () => string> = {
		standard: m['messageOverrides.statusStandard'],
		active: m['messageOverrides.statusActive'],
		sourceChanged: m['messageOverrides.statusSourceChanged'],
		missingKey: m['messageOverrides.statusMissingKey'],
		placeholderMismatch: m['messageOverrides.statusPlaceholderMismatch'],
		excluded: m['messageOverrides.statusExcluded']
	};
	const statusReasons: Partial<Record<EditorRowStatus, () => string>> = {
		sourceChanged: m['messageOverrides.reasonSourceChanged'],
		missingKey: m['messageOverrides.reasonMissingKey'],
		placeholderMismatch: m['messageOverrides.reasonPlaceholderMismatch'],
		excluded: m['messageOverrides.reasonExcluded']
	};

	function statusVariant(status: EditorRowStatus): StatusBadgeVariant {
		if (status === 'standard') return 'neutral';
		return status === 'active' ? 'info' : 'warning';
	}

	/** The reasons of a refused text, in the display language (one line each). */
	function problemLines(problem: MessageOverrideProblem, text: string): string[] {
		switch (problem.code) {
			case 'malformed_locale':
				return [m['messageOverrides.problemMalformedLocale']()];
			case 'locale_not_accepted':
				return [m['messageOverrides.problemLocaleNotAccepted']()];
			case 'unknown_key':
				return [m['messageOverrides.problemUnknownKey']()];
			case 'excluded_key':
				return [m['messageOverrides.problemExcludedKey']()];
			case 'empty_text':
				return [m['messageOverrides.problemEmptyText']()];
			case 'text_too_long':
				return [
					m['messageOverrides.problemTextTooLong']({
						max: formatCount(MAX_OVERRIDE_TEXT_CHARS),
						count: formatCount(countChars(text))
					})
				];
			case 'invalid_character':
				return [m['messageOverrides.problemInvalidCharacter']()];
			case 'placeholder_mismatch': {
				const braced = (names: readonly string[]) => names.map((name) => `{${name}}`).join(' ');
				return [
					...(problem.missing.length > 0
						? [m['messageOverrides.problemPlaceholderMissing']({ names: braced(problem.missing) })]
						: []),
					...(problem.extra.length > 0
						? [m['messageOverrides.problemPlaceholderExtra']({ names: braced(problem.extra) })]
						: [])
				];
			}
			case 'duplicate':
				return [m['messageOverrides.problemDuplicate']()];
		}
	}

	/** The language's name in the display language, with its code: `Japanese (ja)`. */
	function languageName(code: string): string {
		try {
			const name = new Intl.DisplayNames([formatLocale()], { type: 'language' }).of(code);
			return name && name !== code ? `${name} (${code})` : code;
		} catch {
			return code;
		}
	}

	const rows = $derived(catalog && list ? buildEditorRows(catalog, list.rows, locale) : []);
	const counts = $derived(countEditorRows(rows));
	const shown = $derived(filterEditorRows(rows, filter, search));
	const localeOptions = $derived(catalog && list ? editorLocales(catalog, list.rows) : []);
	const selected = $derived(
		selectedKey === null ? null : (rows.find((row) => row.key === selectedKey) ?? null)
	);
	/** What the text box starts from: the stored override, else the standard text. */
	const baseline = $derived(selected ? (selected.override ?? selected.standardText ?? '') : '');
	const dirty = $derived(selected !== null && selected.editable && draft !== baseline);
	const problem = $derived(
		selected?.editable && catalog ? problemOf(entryOf(selected, draft), catalog.rules) : null
	);
	const problems = $derived(problem ? problemLines(problem, draft) : []);
	/** The screen and the server were built from different sets of keys: nothing may be saved. */
	const versionMismatch = $derived(
		outdated || (list !== null && list.fingerprint !== BUILD_FINGERPRINT)
	);
	// Saving a `sourceChanged` text again as it is marks it as looked at.
	const canSave = $derived(
		selected !== null &&
			selected.editable &&
			!versionMismatch &&
			problem === null &&
			busy === null &&
			(dirty || selected.status === 'sourceChanged')
	);

	guardUnsavedChanges({ isDirty: () => dirty, isSaving: () => busy === 'save' });

	/** The lines a CSV file can bring back: not a stored row whose key has gone or cannot be changed. */
	const exportable = $derived(shown.filter((row) => row.editable));
	/** What the chosen file would change, against the rows as they are stored now. */
	const importResult = $derived.by((): CsvImportResult | null => {
		if (importFile === null || catalog === null || list === null) return null;
		if (importFile.stop !== null || importFile.text === null) {
			return { stop: importFile.stop ?? { code: 'empty' }, plan: null };
		}
		return planCsvImport(importFile.text, catalog, list.rows);
	});

	const filterOptions = $derived([
		{
			value: 'all' as const,
			label: m['messageOverrides.filterAll']({ count: formatCount(counts.all) })
		},
		{
			value: 'changed' as const,
			label: m['messageOverrides.filterChanged']({ count: formatCount(counts.changed) })
		},
		{
			value: 'attention' as const,
			label: m['messageOverrides.filterAttention']({ count: formatCount(counts.attention) })
		}
	]);

	const columns: GridColumn<EditorRow>[] = [
		{ id: 'key', header: m['messageOverrides.colKey'](), accessor: 'key', width: 200 },
		{
			id: 'standardText',
			header: m['messageOverrides.colStandard'](),
			accessor: (row) => row.standardText ?? '',
			width: 220
		},
		{
			id: 'override',
			header: m['messageOverrides.colOverride'](),
			accessor: (row) => row.override ?? '',
			width: 220
		},
		{
			id: 'status',
			header: m['messageOverrides.colStatus'](),
			accessor: (row) => statusLabels[row.status](),
			width: 190
		}
	];

	function rowClass(row: EditorRow): string | undefined {
		const classes = [
			row.key === selectedKey ? 'overrides-row-selected' : '',
			needsAttention(row.status) ? 'overrides-row-attention' : ''
		].filter(Boolean);
		return classes.length > 0 ? classes.join(' ') : undefined;
	}

	function describeFailure(err: unknown, summary: string): { summary: string; details: string[] } {
		if (isProviderError(err) && err.body.kind === 'validation') {
			return {
				summary,
				details: err.body.field_errors.map((item) => `${item.field}: ${item.message}`)
			};
		}
		return { summary, details: [err instanceof Error ? err.message : String(err)] };
	}

	/** Reads the standard texts (once) and the stored rows. */
	async function load(): Promise<void> {
		loading = true;
		loadError = null;
		try {
			const [nextCatalog, nextList] = await Promise.all([
				catalog ?? loadStandardCatalog(),
				listMessageOverrides()
			]);
			if (!alive) return;
			catalog = nextCatalog;
			list = nextList;
		} catch (err) {
			if (!alive) return;
			loadError = err instanceof Error ? err.message : String(err);
		} finally {
			if (alive) loading = false;
		}
	}

	$effect(() => {
		untrack(() => void load());
	});

	/**
	 * After a save / reset: the stored rows again, and the text box back on what
	 * is stored. The change itself has succeeded by then, so a failure here is
	 * not reported as its failure: the list makes way for "could not load".
	 */
	async function refresh(): Promise<void> {
		let next: MessageOverrideList;
		try {
			next = await listMessageOverrides();
		} catch (err) {
			if (!alive) return;
			loadError = err instanceof Error ? err.message : String(err);
			list = null;
			selectedKey = null;
			draft = '';
			return;
		}
		if (!alive) return;
		list = next;
		if (selectedKey !== null && !rows.some((row) => row.key === selectedKey)) selectedKey = null;
		draft = baseline;
	}

	async function confirmDiscard(): Promise<boolean> {
		if (!dirty) return true;
		return confirmAction({
			title: m['messageOverrides.discardConfirmTitle'](),
			message: m['messageOverrides.discardConfirmMessage'](),
			confirmLabel: m['messageOverrides.discardConfirmOk'](),
			cancelLabel: m['messageOverrides.cancel']()
		});
	}

	function open(row: EditorRow | null): void {
		selectedKey = row?.key ?? null;
		draft = row ? (row.override ?? row.standardText ?? '') : '';
		done = null;
		failure = null;
		exported = null;
	}

	/** Says `text` to a screen reader, also when it is the same text as the last time. */
	async function announce(text: string): Promise<void> {
		announcement = '';
		await tick();
		if (alive) announcement = text;
	}

	/**
	 * The end of an action: the buttons work again and the result is said. A
	 * button that was disabled meanwhile has dropped the focus to the top of the
	 * page, so it goes back to that button, or to `next` when the button is gone
	 * or still disabled. A focus the user has moved elsewhere stays there.
	 * The focus moves first: its own reading must not cut the result off.
	 */
	async function finish(
		trigger: Element | null,
		next: () => HTMLElement | null,
		result: () => string | null
	): Promise<void> {
		if (!alive) return;
		busy = null;
		await tick();
		if (!alive) return;
		// A button disabled a moment ago, or one in a dialog that is still fading out
		// (inert), counts as focused until the next frame: that focus is lost too.
		const active = document.activeElement;
		if (
			active === null ||
			active === document.body ||
			active.matches(':disabled') ||
			active.closest('[inert]') !== null
		) {
			const usable =
				trigger?.isConnected &&
				trigger !== document.body &&
				!trigger.matches(':disabled') &&
				trigger.closest('[inert]') === null;
			const target = usable && trigger instanceof HTMLElement ? trigger : (next() ?? searchInput);
			target?.focus();
		}
		const text = result();
		if (text !== null) await announce(text);
	}

	const doneText = (): string | null =>
		done === null ? null : `${done} ${m['messageOverrides.reflectHint']()}`;

	async function selectRow(row: EditorRow): Promise<void> {
		if (row.key === selectedKey || busy !== null) return;
		if (!(await confirmDiscard())) return;
		open(row);
		// The focus stays in the list; the editor opens beside it.
		await announce(`${m['messageOverrides.editorHeading']()}: ${row.key}`);
	}

	async function changeLocale(select: HTMLSelectElement): Promise<void> {
		const next = select.value;
		if (next === locale) return;
		if (busy !== null || !(await confirmDiscard())) {
			select.value = locale;
			return;
		}
		locale = next;
		open(null);
	}

	async function save(): Promise<void> {
		if (!selected || !canSave) return;
		const entry = entryOf(selected, draft);
		const trigger = document.activeElement;
		busy = 'save';
		outcomeOnTop = false;
		done = null;
		failure = null;
		try {
			await saveMessageOverrides([entry]);
			if (!alive) return;
			await refresh();
			done = m['messageOverrides.saved']();
		} catch (err) {
			if (!alive) return;
			if (isProviderError(err) && err.body.kind === 'conflict') {
				outdated = true; // The banner says what to do; the typed text stays.
				return;
			}
			failure = describeFailure(
				err,
				isProviderError(err) && err.body.kind === 'validation'
					? m['messageOverrides.saveRefused']()
					: m['messageOverrides.actionFailed']()
			);
		} finally {
			await finish(trigger, () => textInput, doneText);
		}
	}

	async function runReset(
		action: () => Promise<string>,
		next: () => HTMLElement | null
	): Promise<void> {
		const trigger = document.activeElement;
		busy = 'reset';
		outcomeOnTop = false;
		done = null;
		failure = null;
		try {
			const outcome = await action();
			if (!alive) return;
			await refresh();
			done = outcome;
		} catch (err) {
			if (!alive) return;
			failure = describeFailure(err, m['messageOverrides.actionFailed']());
		} finally {
			await finish(trigger, next, doneText);
		}
	}

	async function resetSelected(): Promise<void> {
		const row = selected;
		if (!row || row.override === null || busy !== null) return;
		const confirmed = await confirmAction({
			title: m['messageOverrides.resetConfirmTitle'](),
			message: m['messageOverrides.resetConfirmMessage']({ key: row.key }),
			confirmLabel: m['messageOverrides.reset'](),
			cancelLabel: m['messageOverrides.cancel'](),
			danger: true
		});
		if (!confirmed) return;
		await runReset(
			async () => {
				const { removed } = await resetMessageOverride(row.locale, row.key);
				return removed > 0
					? m['messageOverrides.resetDone']()
					: m['messageOverrides.resetNothing']();
			},
			() => textInput
		);
	}

	async function resetLocale(): Promise<void> {
		if (counts.changed === 0 || busy !== null) return;
		// The text box goes back to what is stored afterwards, whichever line is open.
		if (!(await confirmDiscard())) return;
		const target = locale;
		const confirmed = await confirmAction({
			title: m['messageOverrides.resetLocaleConfirmTitle'](),
			message: m['messageOverrides.resetLocaleConfirmMessage']({
				language: languageName(target),
				count: formatCount(counts.changed)
			}),
			confirmLabel: m['messageOverrides.resetLocale'](),
			cancelLabel: m['messageOverrides.cancel'](),
			danger: true
		});
		if (!confirmed) return;
		await runReset(
			async () => {
				const { removed } = await resetMessageOverridesLocale(target);
				return removed > 0
					? m['messageOverrides.resetLocaleDone']({ count: formatCount(removed) })
					: m['messageOverrides.resetNothing']();
			},
			() => searchInput
		);
	}

	/** Writes the lines on the screen (the language, the filter and the search as they are) to a CSV file. */
	async function exportCsv(): Promise<void> {
		if (busy !== null || exportable.length === 0) return;
		const count = formatCount(exportable.length);
		const trigger = document.activeElement;
		busy = 'export';
		exported = null;
		try {
			const { path } = await saveCsvFile(
				overridesToCsv(exportable),
				csvFilename(`message-overrides-${locale}`)
			);
			if (!alive) return;
			exported = {
				ok: true,
				text:
					path === null
						? m['messageOverrides.csvExported']({ count })
						: m['messageOverrides.csvExportedTo']({ count, path })
			};
		} catch (err) {
			if (!alive) return;
			const detail = err instanceof Error ? err.message : String(err);
			exported = {
				ok: false,
				text: `${m['messageOverrides.csvExportFailed']()} ${m['messageOverrides.serverDetail']({ detail })}`
			};
		} finally {
			await finish(
				trigger,
				() => null,
				() => (exported?.ok ? exported.text : null)
			);
		}
	}

	/** Reads the chosen file and opens the confirmation. Nothing is saved here. */
	async function chooseImportFile(input: HTMLInputElement): Promise<void> {
		const file = input.files?.[0];
		input.value = ''; // the same file can be chosen again after it is corrected
		if (!file || busy !== null) return;
		// The confirmation takes the place of the editor, so an unsaved text goes first.
		if (!(await confirmDiscard())) return;
		draft = baseline;
		done = null;
		failure = null;
		exported = null;
		if (file.size > MAX_CSV_FILE_BYTES) {
			importFile = {
				name: file.name,
				text: null,
				stop: { code: 'file_too_large', bytes: file.size, max: MAX_CSV_FILE_BYTES }
			};
			return;
		}
		busy = 'read'; // A slow file: no second one until this one is read.
		try {
			const decoded = decodeCsvFile(new Uint8Array(await file.arrayBuffer()));
			if (!alive) return;
			importFile = { name: file.name, ...decoded };
		} catch (err) {
			if (!alive) return;
			const detail = err instanceof Error ? err.message : String(err);
			exported = {
				ok: false,
				text: `${m['messageOverrides.csvReadFailed']()} ${m['messageOverrides.serverDetail']({ detail })}`
			};
		} finally {
			if (alive) busy = null;
		}
	}

	async function closeImport(): Promise<void> {
		importFile = null;
		failure = null;
		await tick();
		importButton?.focus();
	}

	/** Saves every change of the confirmed file in one save: all or none. */
	async function saveImport(): Promise<void> {
		const plan = importResult?.plan;
		if (!plan || !canSaveImport(plan) || versionMismatch || busy !== null) return;
		const count = plan.entries.length;
		const trigger = document.activeElement;
		busy = 'import';
		done = null;
		failure = null;
		try {
			await saveMessageOverrides(plan.entries, plan.replaces);
			if (!alive) return;
			await refresh();
			outcomeOnTop = true;
			done = m['messageOverrides.csvSaved']({ count: formatCount(count) });
			importFile = null; // `finish` looks after the focus: the user may have moved it meanwhile.
		} catch (err) {
			if (!alive) return;
			// The confirmation stays open, with the reason.
			if (isProviderError(err) && err.body.kind === 'conflict') {
				// Either the server is of another version (the banner above says so), or
				// somebody changed a text of this file after it was shown: the rows read
				// again give the confirmation its new "now" texts and changes.
				await refresh();
				if (alive && list !== null && !versionMismatch) {
					failure = { summary: m['messageOverrides.csvTextsChanged'](), details: [] };
				}
				return;
			}
			failure = describeFailure(
				err,
				isProviderError(err) && err.body.kind === 'validation'
					? m['messageOverrides.saveRefused']()
					: m['messageOverrides.actionFailed']()
			);
		} finally {
			// The confirmation that stays open may have lost its save button (nothing left to change).
			await finish(
				trigger,
				() => importButton ?? document.getElementById('overrides-csv-heading'),
				doneText
			);
		}
	}

	function reloadPage(): void {
		// With unsaved changes the guard above asks first (the browser's own prompt).
		window.location.reload();
	}
</script>

<div class="page">
	<p class="visually-hidden" role="status" data-testid="overrides-announcement">{announcement}</p>
	<PageHeader
		hideTitle
		title={m['messageOverrides.nav']()}
		description={m['messageOverrides.pageDescription']()}
	/>

	<ul class="notes">
		<li>{m['messageOverrides.noteReflect']()}</li>
		<li>{m['messageOverrides.notePublic']()}</li>
		{#if standardTab}
			<li data-testid="overrides-standard-tab">{m['messageOverrides.standardTabNotice']()}</li>
		{/if}
	</ul>

	{#if versionMismatch}
		<!-- The role is on the sentence, not the box: a live region must not hold a button. -->
		<div class="banner banner--danger" data-testid="overrides-version-mismatch">
			<p role="alert">{m['messageOverrides.versionMismatch']()}</p>
			<button type="button" class="banto-btn banto-btn--secondary" onclick={reloadPage}>
				{m['messageOverrides.reloadPage']()}
			</button>
		</div>
	{/if}

	<!-- Next to the button that was pressed; on its own when the list could not be read again. -->
	{#snippet outcome()}
		{#if done !== null}
			<div class="banner banner--success" data-testid="overrides-done">
				<p>
					<strong>{done}</strong>
					<span>{m['messageOverrides.reflectHint']()}</span>
				</p>
				<button type="button" class="banto-btn banto-btn--secondary" onclick={reloadPage}>
					{m['messageOverrides.reloadPage']()}
				</button>
			</div>
		{/if}
		{#if failure !== null}
			<div class="banner banner--danger" role="alert" data-testid="overrides-failure">
				<p><strong>{failure.summary}</strong></p>
				<ul>
					{#each failure.details as detail (detail)}
						<li>{m['messageOverrides.serverDetail']({ detail })}</li>
					{/each}
				</ul>
			</div>
		{/if}
	{/snippet}

	{#if loadError !== null}
		{@render outcome()}
		<div class="banner banner--danger" data-testid="overrides-load-error">
			<p role="alert">
				<strong>{m['messageOverrides.loadError']()}</strong>
				<span class="detail">{m['messageOverrides.serverDetail']({ detail: loadError })}</span>
			</p>
			<button type="button" class="banto-btn banto-btn--secondary" onclick={() => void load()}>
				{m['messageOverrides.retry']()}
			</button>
		</div>
	{:else if catalog === null || list === null}
		<p class="muted" role="status">{loading ? m['messageOverrides.loading']() : ''}</p>
	{:else if importFile !== null && importResult !== null}
		<CsvImportPanel
			fileName={importFile.name}
			result={importResult}
			saving={busy === 'import'}
			blocked={versionMismatch}
			{failure}
			{problemLines}
			onSave={() => void saveImport()}
			onClose={() => void closeImport()}
		/>
	{:else}
		{#if outcomeOnTop}
			{@render outcome()}
		{/if}
		<div class="toolbar">
			<label class="field">
				<span>{m['messageOverrides.language']()}</span>
				<select
					class="banto-input"
					value={locale}
					data-testid="overrides-locale"
					onchange={(event) => void changeLocale(event.currentTarget)}
				>
					{#each localeOptions as option (option)}
						<option value={option}>{languageName(option)}</option>
					{/each}
				</select>
			</label>
			<label class="field field--grow">
				<span>{m['messageOverrides.search']()}</span>
				<input
					class="banto-input"
					type="search"
					placeholder={m['messageOverrides.searchPlaceholder']()}
					data-testid="overrides-search"
					bind:this={searchInput}
					bind:value={search}
				/>
			</label>
			<div class="field">
				<span id="{uid}-filter">{m['messageOverrides.filterLabel']()}</span>
				<SegmentedControl
					name="{uid}-filter"
					labelledby="{uid}-filter"
					size="sm"
					options={filterOptions}
					bind:value={filter}
				/>
			</div>
			<button
				type="button"
				class="banto-btn banto-btn--secondary reset-locale"
				disabled={counts.changed === 0 || busy !== null}
				data-testid="overrides-reset-locale"
				onclick={() => void resetLocale()}
			>
				{m['messageOverrides.resetLocale']()}
			</button>
			<div class="csv-actions">
				<button
					type="button"
					class="banto-btn banto-btn--secondary"
					disabled={exportable.length === 0 || busy !== null}
					data-testid="overrides-csv-export"
					onclick={() => void exportCsv()}
				>
					{m['messageOverrides.csvExport']({ count: formatCount(exportable.length) })}
				</button>
				<button
					type="button"
					class="banto-btn banto-btn--secondary"
					disabled={busy !== null}
					data-testid="overrides-csv-import"
					bind:this={importButton}
					onclick={() => fileInput?.click()}
				>
					{m['messageOverrides.csvImport']()}
				</button>
				<input
					type="file"
					accept=".csv,text/csv"
					hidden
					data-testid="overrides-csv-input"
					bind:this={fileInput}
					onchange={(event) => void chooseImportFile(event.currentTarget)}
				/>
			</div>
		</div>

		{#if exported !== null}
			<p
				class="banner {exported.ok ? 'banner--success' : 'banner--danger'}"
				role={exported.ok ? undefined : 'alert'}
				data-testid="overrides-csv-exported"
			>
				{exported.text}
			</p>
		{/if}

		<p class="muted" role="status" data-testid="overrides-shown-count">
			{shown.length === 0
				? m['messageOverrides.noRows']()
				: m['messageOverrides.shownCount']({ count: formatCount(shown.length) })}
		</p>

		<div class="layout">
			<section class="grid-wrap">
				<BantoGrid
					rows={shown}
					{columns}
					getRowId={(row) => row.key}
					getRowLabel={(row) => row.key}
					label={m['messageOverrides.gridLabel']()}
					messages={gridMessages()}
					{rowClass}
					onRowClick={(row) => void selectRow(row)}
				/>
			</section>

			<div class="editor-column">
				{#if !outcomeOnTop}
					{@render outcome()}
				{/if}
				<section class="editor" aria-labelledby="{uid}-editor" data-testid="overrides-editor">
					<h2 id="{uid}-editor">{m['messageOverrides.editorHeading']()}</h2>
					{#if selected === null}
						<p class="muted">{m['messageOverrides.editorEmpty']()}</p>
					{:else}
						<dl>
							<dt>{m['messageOverrides.colKey']()}</dt>
							<dd class="key" data-testid="overrides-key">{selected.key}</dd>
							<dt>{m['messageOverrides.colStatus']()}</dt>
							<dd>
								<StatusBadge
									variant={statusVariant(selected.status)}
									label={statusLabels[selected.status]()}
								/>
								{#if statusReasons[selected.status]}
									<p class="reason" data-testid="overrides-reason">
										{statusReasons[selected.status]?.()}
									</p>
								{/if}
							</dd>
							{#if selected.status === 'sourceChanged'}
								<dt>{m['messageOverrides.standardWhenSaved']()}</dt>
								<dd class="text" data-testid="overrides-source-text">{selected.sourceText}</dd>
								<dt>{m['messageOverrides.standardNow']()}</dt>
							{:else}
								<dt>{m['messageOverrides.colStandard']()}</dt>
							{/if}
							<dd class="text" data-testid="overrides-standard-text">
								{#if selected.standardText === null}
									<span class="muted">{m['messageOverrides.standardGone']()}</span>
								{:else}
									{selected.standardText}
								{/if}
							</dd>
							{#if selected.editable}
								<dt>{m['messageOverrides.placeholdersLabel']()}</dt>
								<dd data-testid="overrides-placeholders">
									{#if selected.placeholders.length === 0}
										<span class="muted">{m['messageOverrides.placeholdersNone']()}</span>
									{:else}
										<span class="placeholders">
											{#each selected.placeholders as name (name)}
												<code>{`{${name}}`}</code>
											{/each}
										</span>
										<p class="muted">{m['messageOverrides.placeholdersHelp']()}</p>
									{/if}
								</dd>
							{/if}
						</dl>

						<label class="field text-field" for="{uid}-text">
							<span>{m['messageOverrides.colOverride']()}</span>
						</label>
						<textarea
							id="{uid}-text"
							class="banto-input"
							rows="4"
							readonly={!selected.editable || busy !== null}
							aria-invalid={problems.length > 0}
							aria-describedby="{uid}-text-help {uid}-text-problems"
							data-testid="overrides-text"
							bind:this={textInput}
							bind:value={draft}></textarea>
						<p class="muted" id="{uid}-text-help">
							{m['messageOverrides.textHelp']()}
							<span data-testid="overrides-char-count">
								{m['messageOverrides.charCount']({
									count: formatCount(countChars(draft)),
									max: formatCount(MAX_OVERRIDE_TEXT_CHARS)
								})}
							</span>
						</p>
						<!-- Always in the page, so a reader hears a problem that appears while typing. -->
						<div id="{uid}-text-problems" class="problems" aria-live="polite">
							{#each problems as line (line)}
								<p data-testid="overrides-problem">{line}</p>
							{/each}
						</div>
						{#if selected.updatedBy}
							<p class="muted">{m['messageOverrides.lastSavedBy']({ name: selected.updatedBy })}</p>
						{/if}

						<div class="actions">
							{#if selected.editable}
								<button
									type="button"
									class="banto-btn banto-btn--primary"
									disabled={!canSave}
									data-testid="overrides-save"
									onclick={() => void save()}
								>
									{busy === 'save' ? m['messageOverrides.saving']() : m['messageOverrides.save']()}
								</button>
								<button
									type="button"
									class="banto-btn banto-btn--secondary"
									disabled={!dirty || busy !== null}
									onclick={() => (draft = baseline)}
								>
									{m['messageOverrides.discard']()}
								</button>
							{/if}
							<button
								type="button"
								class="banto-btn banto-btn--secondary"
								disabled={selected.override === null || busy !== null}
								data-testid="overrides-reset"
								onclick={() => void resetSelected()}
							>
								{m['messageOverrides.reset']()}
							</button>
							<UnsavedChangesNotice pending={dirty} label={m['messageOverrides.unsavedNotice']()} />
						</div>
					{/if}
				</section>
			</div>
		</div>
	{/if}
</div>

<style>
	.visually-hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		padding: 0;
		border: 0;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}

	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		min-width: 0;
	}

	.notes {
		margin: 0;
		padding-inline-start: 1.25em;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.muted {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.banner {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2) var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-border);
		border-radius: var(--banto-radius-sm);
		font-size: var(--banto-font-size-md);
		overflow-wrap: anywhere;
	}

	.banner p,
	.banner ul {
		margin: 0;
	}

	.banner p {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-2);
	}

	.banner ul {
		flex: 1 1 100%;
		padding-inline-start: 1.25em;
	}

	.banner--danger {
		border-left-color: var(--banto-danger-solid);
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
	}

	.banner--success {
		border-left-color: var(--banto-success-solid);
		background: var(--banto-success-tint);
		color: var(--banto-success-tint-text);
	}

	.detail {
		opacity: 0.85;
	}

	.toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--banto-space-2) var(--banto-space-3);
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
		max-width: 100%;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.field--grow {
		flex: 1 1 14rem;
	}

	.field :global(.banto-input) {
		max-width: 100%;
		min-width: 0;
	}

	.reset-locale,
	.csv-actions .banto-btn {
		max-width: 100%;
		white-space: normal;
	}

	.csv-actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
		min-width: 0;
		max-width: 100%;
	}

	/* The list and the editor side by side, like the user management page; below each other where it is narrow. */
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 3fr) minmax(360px, 2fr);
		align-items: start;
		gap: var(--banto-space-4);
	}

	.grid-wrap {
		height: clamp(20rem, 100vh - 20rem, 60rem);
		min-width: 0;
	}

	@media (max-width: 1099.98px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}

		.grid-wrap {
			height: clamp(14rem, 45vh, 40rem);
		}
	}

	/* The grid draws its rows itself, so these two reach into it (as the audit log's row classes do). */
	:global(.row.overrides-row-attention) {
		border-left: 3px solid var(--banto-warning-solid);
	}

	:global(.row.overrides-row-selected) {
		background: color-mix(in srgb, var(--banto-primary) 10%, transparent);
		border-left: 3px solid var(--banto-primary);
	}

	.editor-column {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		min-width: 0;
	}

	.editor {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		min-width: 0;
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-top: 3px solid var(--banto-primary);
		border-radius: var(--banto-radius-lg);
		box-shadow: var(--banto-shadow-sm);
		padding: var(--banto-space-4) var(--banto-space-5);
	}

	.editor h2 {
		margin: 0;
		font-size: var(--banto-font-size-md);
	}

	dl {
		display: grid;
		grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
		gap: var(--banto-space-2) var(--banto-space-4);
		margin: 0;
		font-size: var(--banto-font-size-md);
	}

	dt {
		color: var(--banto-text-muted);
	}

	dd {
		margin: 0;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	dd.key {
		font-family: var(--banto-font-mono, monospace);
	}

	dd.text {
		white-space: pre-wrap;
	}

	.reason {
		margin: var(--banto-space-1) 0 0;
	}

	.placeholders {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-2);
	}

	.text-field {
		margin-top: var(--banto-space-2);
	}

	textarea {
		width: 100%;
		min-width: 0;
		resize: vertical;
	}

	.problems {
		color: var(--banto-danger-tint-text);
		font-size: var(--banto-font-size-md);
		overflow-wrap: anywhere;
	}

	.problems p {
		margin: 0;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2) var(--banto-space-3);
	}

	.actions .banto-btn {
		max-width: 100%;
		white-space: normal;
	}

	/* Shared parts that keep their text on one line: let it wrap where the window is narrow. */
	.editor dd :global(.status-badge),
	.editor .actions :global(.banto-unsaved) {
		max-width: 100%;
		white-space: normal;
	}

	/* A narrow window: the names go above their values. */
	@media (max-width: 40rem) {
		dl {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--banto-space-1);
		}

		dd {
			margin-bottom: var(--banto-space-2);
		}

		.editor {
			padding: var(--banto-space-3);
		}
	}
</style>
