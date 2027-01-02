<script lang="ts">
	/**
	 * Demo of `@banto/ui` `Tabs` as document tabs (Issue #1114): three open
	 * documents with the same name, told apart by the stable id the app gives.
	 * A route of its own under `/ui-demo` (reached by URL; the `/ui-demo` page
	 * is a visual baseline and stays as it is).
	 *
	 * What the app owns here, and `Tabs` does not: the list of open documents
	 * (`onclose` removes one), each draft, and the question asked before a
	 * document with unsaved changes closes (cancel / discard / save). A failed
	 * save rejects `confirmClose`: `Tabs` keeps the tab, this page says why.
	 * Nothing is saved anywhere - the "save" is a short wait.
	 */
	import { resolve } from '$app/paths';
	import {
		EmptyState,
		Modal,
		PageHeader,
		SegmentedControl,
		Tabs,
		type SegmentedOption,
		type TabItem
	} from '@banto/ui';
	import { confirmDialogMessages, tabsMessages } from '#lib/banto/i18n.js';
	import * as m from '#lib/paraglide/messages.js';

	interface Doc {
		id: string;
		saved: string;
		draft: string;
	}

	const DOC_IDS = ['doc-1', 'doc-2', 'doc-3'];
	// The second document starts with an unsaved draft, so the question can be tried at once.
	const openAll = (): Doc[] =>
		DOC_IDS.map((id) => ({
			id,
			saved: '',
			draft: id === 'doc-2' ? m['uiDemo.docTabs.sampleDraft']() : ''
		}));

	let docs = $state<Doc[]>(openAll());
	let selected = $state<string | undefined>();
	const isDirty = (doc: Doc): boolean => doc.draft !== doc.saved;

	// Every tab has the same label: the id is what tells the documents apart.
	const tabs: TabItem[] = $derived(
		docs.map((doc) => ({
			id: doc.id,
			label: m['uiDemo.docTabs.docName'](),
			closable: true,
			dirty: isDirty(doc)
		}))
	);

	type SaveOutcome = 'ok' | 'fail';
	let saveOutcome = $state<SaveOutcome>('ok');
	const saveOptions: SegmentedOption<SaveOutcome>[] = $derived([
		{ value: 'ok', label: m['uiDemo.docTabs.save.ok']() },
		{ value: 'fail', label: m['uiDemo.docTabs.save.fail']() }
	]);

	type Status =
		{ kind: 'none' | 'reopened' } | { kind: 'cancelled' | 'saveFailed' | 'closed'; id: string };
	let status = $state<Status>({ kind: 'none' });
	const statusText = $derived.by(() => {
		switch (status.kind) {
			case 'cancelled':
				return m['uiDemo.docTabs.status.cancelled']({ id: status.id });
			case 'saveFailed':
				return m['uiDemo.docTabs.status.saveFailed']({ id: status.id });
			case 'closed':
				return m['uiDemo.docTabs.status.closed']({ id: status.id });
			case 'reopened':
				return m['uiDemo.docTabs.status.reopened']();
			default:
				return m['uiDemo.docTabs.status.none']();
		}
	});

	// The question asked before an unsaved document closes. One at a time: the
	// modal blocks the page while it is open.
	type Choice = 'cancel' | 'discard' | 'save';
	let asking = $state<{ id: string; resolve: (choice: Choice) => void } | null>(null);

	function ask(id: string): Promise<Choice> {
		return new Promise((resolve) => {
			asking = { id, resolve };
		});
	}

	function answer(choice: Choice): void {
		const current = asking;
		asking = null;
		current?.resolve(choice);
	}

	/** The stand-in for a save: a short wait, then the outcome picked above. */
	async function save(id: string): Promise<void> {
		await new Promise((resolve) => setTimeout(resolve, 150));
		if (saveOutcome === 'fail') throw new Error('save failed');
		docs = docs.map((doc) => (doc.id === id ? { ...doc, saved: doc.draft } : doc));
	}

	/** `Tabs` waits for this: `false` or a rejection keeps the tab. */
	async function confirmClose(id: string): Promise<boolean> {
		const doc = docs.find((entry) => entry.id === id);
		if (!doc || !isDirty(doc)) return true;
		const choice = await ask(id);
		if (choice === 'cancel') {
			status = { kind: 'cancelled', id };
			return false;
		}
		if (choice === 'save') {
			try {
				await save(id);
			} catch (error) {
				// Showing the failure is the app's; rethrowing tells `Tabs` not to close.
				status = { kind: 'saveFailed', id };
				throw error;
			}
		}
		return true;
	}

	function handleClose(id: string): void {
		docs = docs.filter((doc) => doc.id !== id);
		status = { kind: 'closed', id };
	}

	function reopen(): void {
		docs = openAll();
		selected = DOC_IDS[0];
		status = { kind: 'reopened' };
	}

	function setDraft(id: string, draft: string): void {
		docs = docs.map((doc) => (doc.id === id ? { ...doc, draft } : doc));
	}

	let tabsRef: Tabs | undefined = $state();
	let emptyAction: HTMLButtonElement | undefined = $state();
</script>

<div class="page">
	<PageHeader
		hideTitle
		title={m['uiDemo.docTabs.title']()}
		description={m['uiDemo.docTabs.intro']()}
	>
		{#snippet actions()}
			<a class="banto-btn banto-btn--secondary" href={resolve('ui-demo')}>
				{m['uiDemo.docTabs.back']()}
			</a>
		{/snippet}
	</PageHeader>

	<div class="knobs">
		<div class="knob">
			<span id="doc-tabs-select-label">{m['uiDemo.docTabs.selectLabel']()}</span>
			<div class="knob-row" role="group" aria-labelledby="doc-tabs-select-label">
				{#each DOC_IDS as id (id)}
					<button
						type="button"
						class="banto-btn banto-btn--secondary"
						data-testid="doc-tabs-select-{id}"
						disabled={!docs.some((doc) => doc.id === id)}
						onclick={() => (selected = id)}
					>
						{id}
					</button>
				{/each}
			</div>
		</div>
		<div class="knob">
			<span id="doc-tabs-save-label">{m['uiDemo.docTabs.save.label']()}</span>
			<SegmentedControl
				options={saveOptions}
				bind:value={saveOutcome}
				name="doc-tabs-save"
				labelledby="doc-tabs-save-label"
			/>
		</div>
		<div class="knob-row">
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				data-testid="doc-tabs-close-selected"
				disabled={selected === undefined}
				onclick={() => selected !== undefined && void tabsRef?.requestClose(selected)}
			>
				{m['uiDemo.docTabs.closeSelected']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				data-testid="doc-tabs-reopen"
				onclick={reopen}
			>
				{m['uiDemo.docTabs.reopen']()}
			</button>
		</div>
	</div>

	<p class="hint" role="status" data-testid="doc-tabs-status">{statusText}</p>
	<p class="hint" data-testid="doc-tabs-selected">
		{m['uiDemo.docTabs.selected']()}: {selected ?? m['uiDemo.docTabs.selectedNone']()}
	</p>

	<div class="stage">
		<Tabs
			bind:this={tabsRef}
			{tabs}
			bind:value={selected}
			label={m['uiDemo.docTabs.label']()}
			{confirmClose}
			onclose={handleClose}
			emptyFocus={() => emptyAction}
			messages={tabsMessages()}
		>
			{#snippet panel(id)}
				{const doc = $derived(docs.find((entry) => entry.id === id))}
				<div class="doc">
					<p class="hint" data-testid="doc-tabs-panel-id">{m['uiDemo.docTabs.panelId']({ id })}</p>
					<label class="field">
						<span class="hint">{m['uiDemo.docTabs.draftLabel']()}</span>
						<input
							class="banto-input"
							data-testid="doc-tabs-draft"
							value={doc?.draft ?? ''}
							oninput={(event) => setDraft(id, event.currentTarget.value)}
						/>
					</label>
				</div>
			{/snippet}
		</Tabs>

		{#if docs.length === 0}
			<EmptyState
				title={m['uiDemo.docTabs.empty.title']()}
				description={m['uiDemo.docTabs.empty.description']()}
			>
				{#snippet action()}
					<button
						bind:this={emptyAction}
						type="button"
						class="banto-btn banto-btn--primary"
						data-testid="doc-tabs-empty-open"
						onclick={reopen}
					>
						{m['uiDemo.docTabs.empty.open']()}
					</button>
				{/snippet}
			</EmptyState>
		{/if}
	</div>
</div>

<Modal
	open={asking !== null}
	title={m['uiDemo.docTabs.confirm.title']()}
	messages={confirmDialogMessages()}
	onclose={() => answer('cancel')}
>
	<div class="confirm">
		<p class="confirm-body">
			{m['uiDemo.docTabs.confirm.body']({
				name: m['uiDemo.docTabs.docName'](),
				id: asking?.id ?? ''
			})}
		</p>
		<div class="knob-row confirm-actions">
			<button
				type="button"
				class="banto-btn banto-btn--secondary"
				data-testid="doc-tabs-confirm-cancel"
				onclick={() => answer('cancel')}
			>
				{m['uiDemo.docTabs.confirm.cancel']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--danger"
				data-testid="doc-tabs-confirm-discard"
				onclick={() => answer('discard')}
			>
				{m['uiDemo.docTabs.confirm.discard']()}
			</button>
			<button
				type="button"
				class="banto-btn banto-btn--primary"
				data-testid="doc-tabs-confirm-save"
				onclick={() => answer('save')}
			>
				{m['uiDemo.docTabs.confirm.save']()}
			</button>
		</div>
	</div>
</Modal>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	.knobs {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--banto-space-4);
	}

	.knob {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
	}

	.knob-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2);
	}

	.hint {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.stage {
		min-width: 0;
	}

	.doc,
	.field,
	.confirm {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.field {
		max-width: 24rem;
	}

	.confirm-body {
		margin: 0;
	}

	.confirm-actions {
		justify-content: flex-end;
	}
</style>
