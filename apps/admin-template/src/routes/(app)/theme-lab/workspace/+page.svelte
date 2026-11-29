<script lang="ts">
	/**
	 * Demo of the workspace background layer (Issue #1000 "ワークスペースの背景レイヤー"; deletable
	 * together with `@banto/dock-svelte`, docs/template-scope.md §3): a `DockHost` with two floating
	 * windows over `@banto/ui`'s `WorkspaceBackground`, passed as the host's `background` snippet.
	 *
	 * - The knobs switch the image (none = the default, the generic demo picture, one that cannot be
	 *   loaded) and its `dim`. With no image, or one that failed, the workspace shows the theme's
	 *   background colour.
	 * - The picture is `./demo-background.svg`, drawn for this demo (no real site or equipment). An
	 *   app passes its own asset the same way.
	 * - The look follows the app's own appearance settings (standard / Glass / Control Room, light /
	 *   dark): nothing here is specific to one preset. Nothing is saved.
	 */
	import { resolve } from '$app/paths';
	import { DockHost, createDockState, type PanelContent } from '@banto/dock-svelte';
	import {
		PageHeader,
		SegmentedControl,
		WorkspaceBackground,
		type SegmentedOption
	} from '@banto/ui';
	import { dockMessages } from '#lib/banto/dockMessages.js';
	import * as m from '#lib/paraglide/messages.js';
	import demoBackground from './demo-background.svg';

	type ImageChoice = 'none' | 'demo' | 'broken';

	/** Bytes that are no image: the load fails without any request leaving the page. */
	const BROKEN_IMAGE = 'data:image/png;base64,AAAA';

	const imageOptions: SegmentedOption<ImageChoice>[] = $derived([
		{ value: 'none', label: m['themeLab.workspace.image.none']() },
		{ value: 'demo', label: m['themeLab.workspace.image.demo']() },
		{ value: 'broken', label: m['themeLab.workspace.image.broken']() }
	]);

	let choice = $state<ImageChoice>('demo');
	let dimPercent = $state(50);
	// The `src` that failed to load (reported by `WorkspaceBackground`).
	let failedSrc = $state<string | null>(null);

	const src = $derived(
		choice === 'demo' ? demoBackground : choice === 'broken' ? BROKEN_IMAGE : null
	);
	// A new selection starts without a failure (also "broken, none, broken").
	$effect.pre(() => {
		void src;
		failedSrc = null;
	});
	const status = $derived(
		src === null
			? m['themeLab.workspace.status.none']()
			: failedSrc === src
				? m['themeLab.workspace.status.error']()
				: m['themeLab.workspace.status.image']()
	);

	const dock = createDockState({
		version: 4,
		floating: [
			{
				id: 'list',
				title: m['themeLab.workspace.panel.list'](),
				x: 32,
				y: 32,
				width: 320,
				height: 220,
				open: true
			},
			{
				id: 'form',
				title: m['themeLab.workspace.panel.form'](),
				x: 400,
				y: 120,
				width: 300,
				height: 200,
				open: true
			}
		],
		docked: null
	});

	const rows = $derived([
		{ name: m['themeLab.workspace.row.a'](), value: '12.4' },
		{ name: m['themeLab.workspace.row.b'](), value: '8.0' },
		{ name: m['themeLab.workspace.row.c'](), value: '31.7' }
	]);
</script>

<div class="page">
	<PageHeader
		hideTitle
		title={m['themeLab.workspace.title']()}
		description={m['themeLab.workspace.intro']()}
	>
		{#snippet actions()}
			<a class="banto-btn banto-btn--secondary" href={resolve('theme-lab')}>
				{m['themeLab.workspace.back']()}
			</a>
		{/snippet}
	</PageHeader>

	<div class="knobs">
		<div class="knob">
			<span id="workspace-bg-image-label">{m['themeLab.workspace.image.label']()}</span>
			<SegmentedControl
				options={imageOptions}
				bind:value={choice}
				name="workspace-bg-image"
				labelledby="workspace-bg-image-label"
			/>
		</div>
		<div class="knob">
			<label for="workspace-bg-dim">{m['themeLab.workspace.dim.label']()}</label>
			<div class="knob-row">
				<input
					id="workspace-bg-dim"
					type="range"
					min="0"
					max="100"
					step="5"
					bind:value={dimPercent}
					disabled={src === null}
					data-testid="workspace-bg-dim"
				/>
				<output for="workspace-bg-dim">{dimPercent}%</output>
			</div>
		</div>
		<p class="hint" role="status" data-testid="workspace-bg-status">{status}</p>
	</div>

	<div class="stage" data-testid="workspace-bg-stage">
		<DockHost {dock} {panel} messages={dockMessages()}>
			{#snippet background()}
				<WorkspaceBackground {src} dim={dimPercent / 100} onerror={(url) => (failedSrc = url)} />
			{/snippet}
		</DockHost>
	</div>
</div>

{#snippet panel(content: PanelContent)}
	<div class="panel-body">
		{#if content.id === 'list'}
			<table class="rows">
				<thead>
					<tr>
						<th scope="col">{m['themeLab.workspace.col.name']()}</th>
						<th scope="col" class="num">{m['themeLab.workspace.col.value']()}</th>
					</tr>
				</thead>
				<tbody>
					{#each rows as row (row.name)}
						<tr>
							<td>{row.name}</td>
							<td class="num">{row.value}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		{:else}
			<div class="knob">
				<label for="workspace-bg-note">{m['themeLab.workspace.field.label']()}</label>
				<input
					id="workspace-bg-note"
					class="banto-input"
					type="text"
					data-testid="workspace-bg-input"
				/>
			</div>
			<button type="button" class="banto-btn banto-btn--primary">
				{m['themeLab.workspace.field.apply']()}
			</button>
		{/if}
	</div>
{/snippet}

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
		align-items: center;
		gap: var(--banto-space-3);
	}

	.hint {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	/* The workspace's shape: tall enough to move the two windows around. */
	.stage {
		height: 32rem;
		min-width: 0;
	}

	/* Opaque on purpose: what is read (a list, an input) never sits on the picture. Not
	   `--banto-surface`: Glass makes that translucent (the window frame keeps it). */
	.panel-body {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--banto-space-3);
		box-sizing: border-box;
		height: 100%;
		padding: var(--banto-space-3);
		overflow: auto;
		background: var(--banto-surface-overlay);
	}

	.rows {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--banto-font-size-md);
	}

	.rows th,
	.rows td {
		padding: var(--banto-space-1) var(--banto-space-2);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: start;
	}

	.rows .num {
		text-align: end;
		font-variant-numeric: tabular-nums;
	}
</style>
