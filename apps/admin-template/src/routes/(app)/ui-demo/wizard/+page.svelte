<script lang="ts">
	// Standalone sample like /ui-demo/document-tabs. The parent keeps the
	// draft across steps and decides when the result can be discarded.
	import { PageHeader, SurfaceCard, Wizard } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';

	type Step = 'input' | 'review' | 'done';
	let current = $state<Step>('input');
	let draft = $state('');
	let attempted = $state(false);
	const names = $derived([
		...new Set(
			draft
				.split('\n')
				.map((line) => line.trim())
				.filter(Boolean)
		)
	]);

	function advance(step: Step) {
		switch (step) {
			case 'input':
				attempted = true;
				if (names.length) current = 'review';
				break;
			case 'review':
				current = 'done';
				break;
			case 'done':
				draft = '';
				attempted = false;
				current = 'input';
		}
	}
</script>

<PageHeader title={m['uiDemo.wizard.title']()} description={m['uiDemo.wizard.intro']()} />
<SurfaceCard>
	<Wizard
		steps={[
			{ id: 'input', label: m['uiDemo.wizard.input']() },
			{ id: 'review', label: m['uiDemo.wizard.review']() },
			{ id: 'done', label: m['uiDemo.wizard.done']() }
		]}
		{current}
		messages={{
			progress: m['uiDemo.wizard.progress'](),
			back: m['uiDemo.wizard.back'](),
			advance:
				current === 'input'
					? m['uiDemo.wizard.next']()
					: current === 'review'
						? m['uiDemo.wizard.apply']()
						: m['uiDemo.wizard.reset']()
		}}
		error={attempted && !names.length ? m['uiDemo.wizard.empty']() : null}
		onback={current === 'review' ? () => (current = 'input') : undefined}
		onadvance={advance}
	>
		{#snippet children(step)}
			{#if step === 'input'}
				<label for="names">{m['uiDemo.wizard.names']()}</label>
				<textarea
					id="names"
					class="banto-input"
					rows="5"
					bind:value={draft}
					aria-invalid={attempted && !names.length}></textarea>
			{:else if step === 'review'}
				<p>{m['uiDemo.wizard.count']({ count: names.length })}</p>
				<ul>
					{#each names as name (name)}<li>{name}</li>{/each}
				</ul>
			{:else}
				<label for="result">{m['uiDemo.wizard.title']()}</label>
				<textarea id="result" class="banto-input" rows="5" readonly value={names.join('\n')}
				></textarea>
			{/if}
		{/snippet}
	</Wizard>
</SurfaceCard>

<style>
	textarea {
		display: block;
		width: 100%;
		height: auto;
		margin-top: var(--banto-space-2);
	}
</style>
