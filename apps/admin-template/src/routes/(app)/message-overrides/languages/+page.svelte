<script lang="ts">
	/**
	 * The languages an administrator adds (Issue #1266, ADR-0044 "段階 4"):
	 * the list with how far each is translated, adding one, changing its name and
	 * fallback language, publishing / unpublishing, and deleting. `admin` only
	 * (`+page.ts`). The translations themselves are written on the edit screen
	 * (`../+page.svelte`), which this screen opens with `?locale=<code>`.
	 *
	 * - An input is checked here before it is sent (`messageOverridesLanguages.ts`),
	 *   so the reason shows in the display language; what the server still
	 *   refuses is shown under its field as the server says it.
	 * - A change or a removal names the `revision` the list showed. When it is
	 *   no longer the stored one (`conflict`), the list is read again and the
	 *   administrator is asked to look again; what was typed stays.
	 * - A removal also names the `textsRevision` of the rows its confirmation
	 *   was counted with: a translation saved on another screen after that
	 *   stops it too. The count, the CSV figures and that value all come from
	 *   ONE read of the rows (`textsRevisions` is computed from the very rows
	 *   of that answer), so what the confirmation says and what the removal
	 *   names can never differ - not even when the texts went and came back
	 *   between two reads. Only the language's own `revision` (which changes
	 *   with every write and never comes back) is read from the list before.
	 * - Nothing changes on the open page: like a saved text, a change shows
	 *   after a reload.
	 * - Every text is under `messageOverrides.`, the prefix that is never
	 *   overridden. The administrator's name for a language is plain text.
	 */
	import { onDestroy, tick, untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { isProviderError } from '@banto/admin-core';
	import { csvFilename } from '@banto/grid-svelte';
	import { PageHeader, StatusBadge } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { locales } from '#lib/paraglide/runtime.js';
	import { chosenLanguage } from '#lib/banto/displayLanguage.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import {
		addMessageLanguage,
		listMessageLanguages,
		listMessageOverrides,
		removeMessageLanguage,
		updateMessageLanguage,
		type MessageLanguageRow
	} from '#lib/banto/messageOverridesAdmin.js';
	import { overridesToCsv } from '#lib/banto/messageOverridesCsv.js';
	import { reopenWithMessages } from '#lib/banto/messageOverridesLoader.js';
	import { trialChoice } from '#lib/banto/messageTrial.js';
	import {
		MAX_LANGUAGE_NAME_CHARS,
		MAX_MESSAGE_LANGUAGES,
		checkLanguageSettings,
		checkNewLanguage,
		type MessageLanguageField,
		type MessageLanguageProblem
	} from '#lib/banto/messageOverridesLanguages.js';
	import {
		buildEditorRows,
		withAddedLanguages,
		type StandardCatalog
	} from '#lib/banto/messageOverridesRows.js';
	import { saveCsvFile } from '#lib/banto/csvFile.js';
	import { restoreLostFocus } from '../focus.js';
	import { standardLanguageName, withCode } from '../languageNames.js';
	import { loadStandardCatalog } from '../standardMessages.js';
	import {
		csvExportNote,
		deleteConfirm,
		problemText,
		progressText,
		publishConfirm,
		textsOutsideCsv,
		unpublishConfirm
	} from './languageTexts.js';

	type FieldErrors = Record<MessageLanguageField, string[]>;
	const noErrors = (): FieldErrors => ({ code: [], name: [], fallbackLocale: [] });

	const uid = $props.id();
	const standardLocales: readonly string[] = locales;
	const editHref = (code: string): string =>
		`${resolve('message-overrides')}?locale=${encodeURIComponent(code)}`;

	let languages = $state.raw<MessageLanguageRow[] | null>(null);
	let loading = $state(true);
	let loadError = $state<{ text: string; detail: string | null } | null>(null);
	let busy = $state<'add' | 'update' | 'publish' | 'remove' | 'export' | null>(null);

	let form = $state({ code: '', name: '', fallbackLocale: standardLocales[0] });
	let addErrors = $state.raw<FieldErrors>(noErrors());
	/**
	 * The language whose name and fallback language are being changed.
	 * `revision` is the one these values were read with, not the list's: another
	 * action reads the list again while the form is open, and saving the old
	 * values with the new revision would overwrite somebody else's change.
	 */
	let editing = $state<{
		code: string;
		revision: string;
		name: string;
		fallbackLocale: string;
	} | null>(null);
	let editErrors = $state.raw<FieldErrors>(noErrors());

	/** The outcome of the last action: shown until the next one. */
	let done = $state.raw<{
		text: string;
		/** What else to say: that a reload shows it, or that this very page uses the language. */
		hint: string | null;
		/** What else to know about the result; unlike `hint` it offers no reload. */
		note?: string | null;
		/** The language to offer "edit translations" for. */
		editCode: string | null;
	} | null>(null);
	let failure = $state.raw<{ summary: string; details: string[] } | null>(null);
	/** What a screen reader hears; the region is always in the page (see the edit screen). */
	let announcement = $state('');

	let listHeading = $state<HTMLElement | null>(null);
	let codeInput = $state<HTMLInputElement | null>(null);
	let nameInput = $state<HTMLInputElement | null>(null);
	let editNameInput = $state<HTMLInputElement | null>(null);
	let catalog: StandardCatalog | null = null;
	/** Per language: the `textsRevision` its translations had when they were last exported on this page ('' = none). */
	const exported = new Map<string, string>();

	let alive = true;
	onDestroy(() => (alive = false));

	const full = $derived((languages?.length ?? 0) >= MAX_MESSAGE_LANGUAGES);
	const fallbackOf = (row: { fallbackLocale: string }): string =>
		standardLanguageName(row.fallbackLocale);
	const button = (action: string, code: string): HTMLElement | null =>
		document.getElementById(`${uid}-${action}-${code}`);

	function errorsOf(problems: readonly MessageLanguageProblem[], name: string): FieldErrors {
		const errors = noErrors();
		for (const problem of problems) errors[problem.field].push(problemText(problem, name));
		return errors;
	}

	const messageOf = (err: unknown): string => (err instanceof Error ? err.message : String(err));

	/**
	 * A refused input (`validation`): the server's reasons, under the field each
	 * names. `null` for any other error.
	 */
	function serverErrors(err: unknown): FieldErrors | null {
		if (!isProviderError(err) || err.body.kind !== 'validation') return null;
		const errors = noErrors();
		const other: string[] = [];
		for (const { field, message } of err.body.field_errors) {
			const detail = m['messageOverrides.serverDetail']({ detail: message });
			if (field === 'code' || field === 'name' || field === 'fallbackLocale') {
				errors[field].push(detail);
			} else {
				other.push(`${field}: ${message}`);
			}
		}
		failure = { summary: m['messageOverrides.langRefused'](), details: other };
		return errors;
	}

	async function load(): Promise<void> {
		loading = true;
		loadError = null;
		try {
			const next = await listMessageLanguages();
			if (alive) languages = next;
		} catch (err) {
			if (!alive) return;
			loadError =
				isProviderError(err) && err.body.kind === 'not_found'
					? { text: m['messageOverrides.langNotSupported'](), detail: null }
					: { text: m['messageOverrides.langLoadError'](), detail: messageOf(err) };
		} finally {
			if (alive) loading = false;
		}
	}

	$effect(() => {
		untrack(() => void load());
	});

	/** The list again after an action. The action has succeeded by then: a failure here only shows "could not load". */
	async function reread(): Promise<void> {
		try {
			const next = await listMessageLanguages();
			if (alive) languages = next;
		} catch (err) {
			if (!alive) return;
			languages = null;
			editing = null;
			loadError = { text: m['messageOverrides.langLoadError'](), detail: messageOf(err) };
		}
	}

	/** Says `text` to a screen reader, also when it is the same text as the last time. */
	async function announce(text: string): Promise<void> {
		announcement = '';
		await tick();
		if (alive) announcement = text;
	}

	function start(action: NonNullable<typeof busy>): Element | null {
		busy = action;
		done = null;
		failure = null;
		return document.activeElement;
	}

	/** The end of an action: the buttons work again, a lost focus is put back, the result is said. */
	async function finish(trigger: Element | null, next: () => HTMLElement | null): Promise<void> {
		if (!alive) return;
		busy = null;
		await tick();
		if (!alive) return;
		// The focus moves first: its own reading must not cut the result off.
		restoreLostFocus(trigger, () => next() ?? listHeading);
		// A failure is its own alert; a success has controls beside it, so it is said here.
		if (done !== null) await announce([done.text, done.hint, done.note].filter(Boolean).join(' '));
	}

	/**
	 * A change the server did not make because the language is no longer the
	 * one this screen showed: the list is read again and the administrator is
	 * told. `true` when `err` was such a refusal. `removal`: it was a removal
	 * that was refused, which says so and has nothing to do with the form.
	 */
	async function staleLanguage(err: unknown, code: string, removal = false): Promise<boolean> {
		if (!isProviderError(err)) return false;
		const kind = err.body.kind;
		if (kind !== 'conflict' && kind !== 'not_found') return false;
		await reread();
		if (!alive || languages === null) return true;
		const still = languages.find((language) => language.code === code);
		if (editing?.code === code) {
			// The administrator is told now, so the next save is made knowingly.
			// Not after a refused removal: its message is not about the form, and
			// a save of the form then says so itself first.
			if (!still) editing = null;
			else if (!removal) editing.revision = still.revision;
		}
		const changed = removal
			? m['messageOverrides.langDeleteConflict']()
			: m['messageOverrides.langConflict']();
		failure = { summary: still ? changed : m['messageOverrides.langGone'](), details: [] };
		return true;
	}

	function describe(err: unknown): void {
		failure = { summary: m['messageOverrides.actionFailed'](), details: [messageOf(err)] };
	}

	/** What to add to "done" when the change touches what people see. */
	function reflectHint(row: MessageLanguageRow, leavesUse: boolean): string | null {
		if (leavesUse && chosenLanguage() === row.code) {
			return m['messageOverrides.langInUseNotice']({ language: fallbackOf(row) });
		}
		return m['messageOverrides.reflectHint']();
	}

	async function add(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (busy !== null || languages === null) return;
		const input = { ...form, code: form.code.trim() };
		const problems = checkNewLanguage(input, {
			standardLocales,
			existingCodes: languages.map((language) => language.code)
		});
		addErrors = errorsOf(problems, input.name);
		if (problems.length > 0) {
			(problems[0].field === 'name' ? nameInput : codeInput)?.focus();
			return;
		}
		const trigger = start('add');
		try {
			const added = await addMessageLanguage(input.code, input.name, input.fallbackLocale);
			if (!alive) return;
			await reread();
			form = { code: '', name: '', fallbackLocale: input.fallbackLocale };
			done = {
				text: m['messageOverrides.langAdded']({ name: added.name }),
				hint: null,
				editCode: added.code
			};
		} catch (err) {
			if (!alive) return;
			const refused = serverErrors(err);
			if (refused !== null) addErrors = refused;
			else describe(err);
		} finally {
			await finish(trigger, () => codeInput);
		}
	}

	async function openEdit(row: MessageLanguageRow): Promise<void> {
		if (busy !== null) return;
		editing = {
			code: row.code,
			revision: row.revision,
			name: row.name,
			fallbackLocale: row.fallbackLocale
		};
		editErrors = noErrors();
		await tick();
		editNameInput?.focus();
	}

	async function closeEdit(): Promise<void> {
		const code = editing?.code;
		editing = null;
		await tick();
		if (code !== undefined) button('edit', code)?.focus();
	}

	async function saveEdit(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		const input = editing;
		const row = languages?.find((language) => language.code === input?.code);
		if (busy !== null || !input || !row) return;
		const problems = checkLanguageSettings(input, { standardLocales });
		editErrors = errorsOf(problems, input.name);
		if (problems.length > 0) {
			editNameInput?.focus();
			return;
		}
		const trigger = start('update');
		try {
			const saved = await updateMessageLanguage(row.code, {
				revision: input.revision,
				name: input.name,
				fallbackLocale: input.fallbackLocale,
				published: row.published
			});
			if (!alive) return;
			await reread();
			editing = null;
			done = {
				text: m['messageOverrides.langUpdated']({ name: saved.name }),
				hint: saved.published ? m['messageOverrides.reflectHint']() : null,
				editCode: null
			};
		} catch (err) {
			if (!alive) return;
			if (await staleLanguage(err, row.code)) return;
			const refused = serverErrors(err);
			if (refused !== null) editErrors = refused;
			else describe(err);
		} finally {
			await finish(trigger, () => button('edit', row.code));
		}
	}

	async function setPublished(row: MessageLanguageRow, published: boolean): Promise<void> {
		if (busy !== null) return;
		const confirmed = await confirmAction(
			published ? publishConfirm(row, fallbackOf(row)) : unpublishConfirm(row, fallbackOf(row))
		);
		if (!confirmed || !alive) return;
		const trigger = start('publish');
		try {
			await updateMessageLanguage(row.code, {
				revision: row.revision,
				name: row.name,
				fallbackLocale: row.fallbackLocale,
				published
			});
			if (!alive) return;
			await reread();
			done = {
				text: published
					? m['messageOverrides.langPublished']({ name: row.name })
					: m['messageOverrides.langUnpublished']({ name: row.name }),
				hint: reflectHint(row, !published),
				editCode: null
			};
		} catch (err) {
			if (!alive) return;
			if (!(await staleLanguage(err, row.code))) describe(err);
		} finally {
			await finish(trigger, () => button('publish', row.code));
		}
	}

	/**
	 * The language as the server has it now (its `revision`, name and
	 * published state), with the list it is in (shown from here on); `null` -
	 * and said - when it is no longer there. The texts are read after it
	 * ({@link storedTexts}), in one read of their own.
	 */
	async function currentLanguage(
		code: string
	): Promise<{ row: MessageLanguageRow; list: MessageLanguageRow[] } | null> {
		const list = await listMessageLanguages();
		if (!alive) return null;
		languages = list;
		const row = list.find((language) => language.code === code);
		if (row) return { row, list };
		if (editing?.code === code) editing = null;
		failure = { summary: m['messageOverrides.langGone'](), details: [] };
		return null;
	}

	/**
	 * The stored rows and this build's standard texts (read once), with the
	 * lines the CSV file of `code` holds: the ones a new text can be saved for,
	 * so that the file can be imported again. `textsRevision` is what the rows
	 * of this same read are recognised by ('' when `code` has none).
	 */
	async function storedTexts(code: string, list: readonly MessageLanguageRow[]) {
		const [standard, { rows, textsRevisions }] = await Promise.all([
			catalog ?? loadStandardCatalog(),
			listMessageOverrides()
		]);
		catalog = standard;
		const lines = buildEditorRows(withAddedLanguages(standard, list), rows, code).filter(
			(line) => line.editable
		);
		return {
			lines,
			texts: rows.filter((stored) => stored.locale === code).length,
			textsRevision: textsRevisions?.[code] ?? '',
			outsideCsv: textsOutsideCsv(
				rows,
				code,
				lines.map((line) => line.key)
			)
		};
	}

	/** Every key of the language with its translation (empty where there is none): a copy to keep, or to translate in. */
	async function exportCsv(row: MessageLanguageRow): Promise<void> {
		if (busy !== null || languages === null) return;
		const trigger = start('export');
		try {
			const seen = await currentLanguage(row.code);
			if (seen === null) return;
			const { lines, outsideCsv, textsRevision } = await storedTexts(row.code, seen.list);
			const { path } = await saveCsvFile(
				overridesToCsv(lines),
				csvFilename(`message-overrides-${row.code}`)
			);
			if (!alive) return;
			exported.set(row.code, textsRevision);
			const count = formatCount(lines.length);
			done = {
				text:
					path === null
						? m['messageOverrides.csvExported']({ count })
						: m['messageOverrides.csvExportedTo']({ count, path }),
				hint: null,
				note: csvExportNote(outsideCsv),
				editCode: null
			};
		} catch (err) {
			if (!alive) return;
			failure = { summary: m['messageOverrides.csvExportFailed'](), details: [messageOf(err)] };
		} finally {
			await finish(trigger, () => button('export', row.code));
		}
	}

	async function remove(row: MessageLanguageRow): Promise<void> {
		if (busy !== null) return;
		const trigger = start('remove');
		try {
			// The language as it is now, then its texts: every stored one goes
			// with it, also those no screen shows and no CSV file holds.
			const seen = await currentLanguage(row.code);
			if (seen === null) return;
			const { texts, outsideCsv, textsRevision } = await storedTexts(row.code, seen.list);
			if (!alive) return;
			const before = exported.get(row.code);
			const counts = {
				texts,
				outsideCsv,
				changedSinceExport: before !== undefined && before !== textsRevision
			};
			const confirmed = await confirmAction(deleteConfirm(seen.row, counts, fallbackOf(seen.row)));
			if (!confirmed || !alive) return;
			// With what the confirmation was counted with, however long it stayed open.
			const { removed } = await removeMessageLanguage(row.code, {
				revision: seen.row.revision,
				textsRevision
			});
			if (!alive) return;
			exported.delete(row.code);
			if (editing?.code === row.code) editing = null;
			await reread();
			done = {
				text: m['messageOverrides.langDeleted']({
					name: seen.row.name,
					count: formatCount(removed)
				}),
				hint: seen.row.published ? reflectHint(seen.row, true) : null,
				editCode: null
			};
		} catch (err) {
			if (!alive) return;
			if (!(await staleLanguage(err, row.code, true))) describe(err);
		} finally {
			// The line is gone after a removal: the focus goes to the list's heading.
			await finish(trigger, () => button('delete', row.code));
		}
	}

	function reloadPage(): void {
		window.location.reload();
	}
</script>

{#snippet fieldErrors(id: string, lines: string[])}
	<!-- Always in the page, so a reader hears a reason that appears. Sentences only: no control in a live region. -->
	<div {id} class="problems" aria-live="polite">
		{#each lines as line (line)}
			<p data-testid="languages-problem">{line}</p>
		{/each}
	</div>
{/snippet}

{#snippet fallbackOptions()}
	{#each standardLocales as locale (locale)}
		<option value={locale}>{withCode(standardLanguageName(locale), locale)}</option>
	{/each}
{/snippet}

<div class="page">
	<p class="visually-hidden" role="status" data-testid="languages-announcement">{announcement}</p>
	<PageHeader
		hideTitle
		title={m['messageOverrides.langHeading']()}
		description={m['messageOverrides.langPageDescription']()}
	/>
	<p class="back">
		<a href={resolve('message-overrides')} data-testid="languages-back">
			{m['messageOverrides.langBackToTexts']()}
		</a>
	</p>

	{#if done !== null}
		<!-- Not a live region (it holds controls): the announcement above says it. -->
		<div class="banner banner--success" data-testid="languages-done">
			<p>
				<strong>{done.text}</strong>
				{#if done.hint !== null}<span>{done.hint}</span>{/if}
				{#if done.note}<span data-testid="languages-done-note">{done.note}</span>{/if}
			</p>
			{#if done.editCode !== null}
				<a
					class="banto-btn banto-btn--secondary"
					href={editHref(done.editCode)}
					data-testid="languages-done-edit"
				>
					{m['messageOverrides.langEditTexts']()}
				</a>
			{/if}
			{#if done.hint !== null}
				<button type="button" class="banto-btn banto-btn--secondary" onclick={reloadPage}>
					{m['messageOverrides.reloadPage']()}
				</button>
			{/if}
		</div>
	{/if}
	{#if failure !== null}
		<div class="banner banner--danger" role="alert" data-testid="languages-failure">
			<p><strong>{failure.summary}</strong></p>
			{#if failure.details.length > 0}
				<ul>
					{#each failure.details as detail (detail)}
						<li>{m['messageOverrides.serverDetail']({ detail })}</li>
					{/each}
				</ul>
			{/if}
		</div>
	{/if}

	{#if loadError !== null}
		<div class="banner banner--danger" data-testid="languages-load-error">
			<p role="alert">
				<strong>{loadError.text}</strong>
				{#if loadError.detail !== null}
					<span class="detail">
						{m['messageOverrides.serverDetail']({ detail: loadError.detail })}
					</span>
				{/if}
			</p>
			<button type="button" class="banto-btn banto-btn--secondary" onclick={() => void load()}>
				{m['messageOverrides.retry']()}
			</button>
		</div>
	{:else if languages === null}
		<p class="muted" role="status">{loading ? m['messageOverrides.loading']() : ''}</p>
	{:else}
		<section aria-labelledby="{uid}-added">
			<h2 id="{uid}-added" tabindex="-1" bind:this={listHeading} data-testid="languages-heading">
				{m['messageOverrides.langAddedHeading']({
					count: formatCount(languages.length),
					max: formatCount(MAX_MESSAGE_LANGUAGES)
				})}
			</h2>
			{#if languages.length === 0}
				<p class="muted" data-testid="languages-empty">{m['messageOverrides.langEmpty']()}</p>
			{:else}
				<ul class="cards">
					{#each languages as row (row.code)}
						{const nameId = $derived(`${uid}-name-${row.code}`)}
						<li class="card" data-testid="language-{row.code}">
							<div class="card-head">
								<h3 id={nameId}>{row.name}</h3>
								<code>{row.code}</code>
								<StatusBadge
									variant={row.published ? 'success' : 'neutral'}
									label={row.published
										? m['messageOverrides.langStatusPublished']()
										: m['messageOverrides.langStatusDraft']()}
								/>
							</div>
							<dl>
								<dt>{m['messageOverrides.langFallback']()}</dt>
								<dd>{withCode(fallbackOf(row), row.fallbackLocale)}</dd>
								<dt>{m['messageOverrides.langProgress']()}</dt>
								<dd data-testid="language-progress">{progressText(row)}</dd>
							</dl>
							{#if editing?.code === row.code}
								<form
									class="edit"
									novalidate
									aria-label={m['messageOverrides.langEditHeading']({ name: row.name })}
									data-testid="language-edit-form"
									onsubmit={(event) => void saveEdit(event)}
								>
									<label class="field">
										<span>{m['messageOverrides.langName']()}</span>
										<input
											class="banto-input"
											type="text"
											autocomplete="off"
											readonly={busy !== null}
											aria-invalid={editErrors.name.length > 0}
											aria-describedby="{uid}-edit-name-problems"
											bind:this={editNameInput}
											bind:value={editing.name}
										/>
									</label>
									{@render fieldErrors(`${uid}-edit-name-problems`, editErrors.name)}
									<label class="field">
										<span>{m['messageOverrides.langFallback']()}</span>
										<select
											class="banto-input"
											disabled={busy !== null}
											aria-invalid={editErrors.fallbackLocale.length > 0}
											aria-describedby="{uid}-edit-fallback-problems"
											bind:value={editing.fallbackLocale}
										>
											{@render fallbackOptions()}
										</select>
									</label>
									{@render fieldErrors(`${uid}-edit-fallback-problems`, editErrors.fallbackLocale)}
									<div class="actions">
										<button
											type="submit"
											class="banto-btn banto-btn--primary"
											disabled={busy !== null}
											data-testid="language-edit-save"
										>
											{busy === 'update'
												? m['messageOverrides.saving']()
												: m['messageOverrides.save']()}
										</button>
										<button
											type="button"
											class="banto-btn banto-btn--secondary"
											disabled={busy !== null}
											onclick={() => void closeEdit()}
										>
											{m['messageOverrides.cancel']()}
										</button>
									</div>
								</form>
							{:else}
								<div class="actions">
									<a
										class="banto-btn banto-btn--secondary"
										href={editHref(row.code)}
										aria-describedby={nameId}
										data-testid="language-texts"
									>
										{m['messageOverrides.langEditTexts']()}
									</a>
									<button
										type="button"
										id="{uid}-edit-{row.code}"
										class="banto-btn banto-btn--secondary"
										disabled={busy !== null}
										aria-describedby={nameId}
										data-testid="language-edit"
										onclick={() => void openEdit(row)}
									>
										{m['messageOverrides.langEdit']()}
									</button>
									<button
										type="button"
										id="{uid}-publish-{row.code}"
										class="banto-btn banto-btn--secondary"
										disabled={busy !== null}
										aria-describedby={nameId}
										data-testid="language-publish"
										onclick={() => void setPublished(row, !row.published)}
									>
										{row.published
											? m['messageOverrides.langUnpublish']()
											: m['messageOverrides.langPublish']()}
									</button>
									<!-- This tab only, published or not: the page is opened again (ADR-0044 "試し表示"). -->
									<button
										type="button"
										class="banto-btn banto-btn--secondary"
										disabled={busy !== null}
										aria-describedby={nameId}
										data-testid="language-trial"
										onclick={() => reopenWithMessages(trialChoice(row.code))}
									>
										{m['messageOverrides.langTrial']()}
									</button>
									<button
										type="button"
										id="{uid}-export-{row.code}"
										class="banto-btn banto-btn--secondary"
										disabled={busy !== null}
										aria-describedby={nameId}
										data-testid="language-export"
										onclick={() => void exportCsv(row)}
									>
										{m['messageOverrides.langExport']()}
									</button>
									<button
										type="button"
										id="{uid}-delete-{row.code}"
										class="banto-btn banto-btn--secondary"
										disabled={busy !== null}
										aria-describedby={nameId}
										data-testid="language-delete"
										onclick={() => void remove(row)}
									>
										{m['messageOverrides.langDelete']()}
									</button>
								</div>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section aria-labelledby="{uid}-standard" data-testid="languages-standard">
			<h2 id="{uid}-standard">{m['messageOverrides.langStandardHeading']()}</h2>
			<p>
				{standardLocales
					.map((locale) => withCode(standardLanguageName(locale), locale))
					.join(' / ')}
			</p>
			<p class="muted">{m['messageOverrides.langStandardNote']()}</p>
		</section>

		<section aria-labelledby="{uid}-add">
			<h2 id="{uid}-add">{m['messageOverrides.langAddHeading']()}</h2>
			<p class="muted">{m['messageOverrides.langAddIntro']()}</p>
			{#if full}
				<p class="muted" data-testid="languages-limit">
					{m['messageOverrides.langLimitReached']({ max: formatCount(MAX_MESSAGE_LANGUAGES) })}
				</p>
			{/if}
			<form
				class="add"
				novalidate
				data-testid="languages-add-form"
				onsubmit={(event) => void add(event)}
			>
				<label class="field">
					<span>{m['messageOverrides.langCode']()}</span>
					<input
						class="banto-input"
						type="text"
						autocomplete="off"
						autocapitalize="off"
						spellcheck="false"
						maxlength="35"
						disabled={full}
						readonly={busy !== null}
						aria-invalid={addErrors.code.length > 0}
						aria-describedby="{uid}-code-help {uid}-code-problems"
						data-testid="languages-code"
						bind:this={codeInput}
						bind:value={form.code}
					/>
				</label>
				<p class="muted" id="{uid}-code-help">{m['messageOverrides.langCodeHelp']()}</p>
				{@render fieldErrors(`${uid}-code-problems`, addErrors.code)}
				<label class="field">
					<span>{m['messageOverrides.langName']()}</span>
					<input
						class="banto-input"
						type="text"
						autocomplete="off"
						disabled={full}
						readonly={busy !== null}
						aria-invalid={addErrors.name.length > 0}
						aria-describedby="{uid}-name-help {uid}-name-problems"
						data-testid="languages-name"
						bind:this={nameInput}
						bind:value={form.name}
					/>
				</label>
				<p class="muted" id="{uid}-name-help">
					{m['messageOverrides.langNameHelp']({ max: formatCount(MAX_LANGUAGE_NAME_CHARS) })}
				</p>
				{@render fieldErrors(`${uid}-name-problems`, addErrors.name)}
				<label class="field">
					<span>{m['messageOverrides.langFallback']()}</span>
					<select
						class="banto-input"
						disabled={full || busy !== null}
						aria-invalid={addErrors.fallbackLocale.length > 0}
						aria-describedby="{uid}-fallback-help {uid}-fallback-problems"
						data-testid="languages-fallback"
						bind:value={form.fallbackLocale}
					>
						{@render fallbackOptions()}
					</select>
				</label>
				<p class="muted" id="{uid}-fallback-help">{m['messageOverrides.langFallbackHelp']()}</p>
				{@render fieldErrors(`${uid}-fallback-problems`, addErrors.fallbackLocale)}
				<div class="actions">
					<button
						type="submit"
						class="banto-btn banto-btn--primary"
						disabled={full || busy !== null}
						data-testid="languages-add"
					>
						{busy === 'add' ? m['messageOverrides.langAdding']() : m['messageOverrides.langAdd']()}
					</button>
				</div>
			</form>
		</section>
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
		gap: var(--banto-space-4);
		min-width: 0;
	}

	.back,
	section p {
		margin: 0;
	}

	.back a {
		color: var(--banto-primary);
		font-size: var(--banto-font-size-sm);
		text-decoration: underline;
	}

	section {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		min-width: 0;
	}

	h2,
	h3 {
		margin: 0;
		overflow-wrap: anywhere;
	}

	h2 {
		font-size: var(--banto-font-size-lg);
	}

	h3 {
		font-size: var(--banto-font-size-md);
	}

	.muted {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.cards {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.card {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		min-width: 0;
		padding: var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface);
	}

	.card-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-1) var(--banto-space-3);
		min-width: 0;
	}

	dl {
		display: grid;
		grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
		gap: var(--banto-space-1) var(--banto-space-3);
		margin: 0;
		font-size: var(--banto-font-size-sm);
	}

	dt {
		color: var(--banto-text-muted);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
	}

	.actions .banto-btn {
		max-width: 100%;
		white-space: normal;
	}

	.add,
	.edit {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
		max-width: 32rem;
		min-width: 0;
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.field :global(.banto-input) {
		max-width: 100%;
		min-width: 0;
	}

	.problems {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		color: var(--banto-danger-tint-text);
		font-size: var(--banto-font-size-sm);
	}

	.problems p {
		margin: 0;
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
</style>
