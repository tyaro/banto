<script lang="ts">
	/**
	 * Theme lab (Issue #690, design-ux-review-2026-11 E-3): move the design
	 * tokens (brand hue, corner radius, density, font, light / dark) and see
	 * them on a sample of the shared parts, then take the changed variables
	 * home as CSS. Like `/ui-demo`, the sidebar entry exists only in the demo
	 * build (`demoOnly` in navigation.ts); the route itself is reachable by URL
	 * in every build.
	 *
	 * The knobs act only inside the preview element: it carries a nested
	 * `data-theme` (banto.css re-derives the role colours on every `[data-theme]`
	 * element), `data-banto-density` and the variables as an inline style. The
	 * shell is untouched. Nothing is saved: a reload returns to the defaults.
	 * The preset knob (Issue #1000) works the same way: the preview always
	 * carries its own `data-banto-preset` (`standard` or `control-room`), which
	 * makes it a preset boundary - the shell's preset stops there, so Standard
	 * can be checked inside a control-room shell and the other way round.
	 * control-room adds a corner switch (A sharp / B round) that only changes
	 * the three radius tokens.
	 * The CSS text and the contrast ratios come from `#lib/themeLab.js`
	 * (pure, unit-tested).
	 */
	import {
		DateInput,
		Modal,
		PageHeader,
		SegmentedControl,
		StatusBadge,
		SurfaceCard,
		Tabs,
		ToastHost,
		createToastStore,
		type SegmentedOption,
		type StatusBadgeVariant,
		type TabItem
	} from '@banto/ui';
	import { BantoGrid, columnsFromSchema, type CellTone } from '@banto/grid-svelte';
	import { onMount } from 'svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { formatLocale } from '#lib/banto/displayLanguage.js';
	import { copyText } from '#lib/clipboard.js';
	import { columnValidationMessages, dateInputMessages, gridMessages } from '#lib/banto/i18n.js';
	import {
		DEFAULT_STATE,
		LAB_FONTS,
		MAX_RADIUS_MD,
		clampHue,
		clampRadius,
		contrastRows,
		exportCss,
		isDefaultState,
		labRadii,
		previewStyle,
		type ContrastId,
		type LabCorners,
		type LabDensity,
		type LabFontId,
		type LabPreset,
		type LabState,
		type LabTheme
	} from '#lib/themeLab.js';
	// [scaffold:charts] begin
	import ThemeLabCharts from './ThemeLabCharts.svelte';
	// [scaffold:charts] end
	// [scaffold:dock] begin
	import { resolve } from '$app/paths';
	// [scaffold:dock] end

	let hue = $state(DEFAULT_STATE.hue);
	let radiusMd = $state(DEFAULT_STATE.radiusMd);
	let density = $state<LabDensity>(DEFAULT_STATE.density);
	let font = $state<LabFontId>(DEFAULT_STATE.font);
	let theme = $state<LabTheme>(DEFAULT_STATE.theme);
	let preset = $state<LabPreset>(DEFAULT_STATE.preset);
	let corners = $state<LabCorners>(DEFAULT_STATE.corners);

	const lab: LabState = $derived({ hue, radiusMd, density, font, theme, preset, corners });
	const controlRoom = $derived(preset === 'control-room');
	const radii = $derived(labRadii(lab));
	const css = $derived(exportCss(lab));
	const unchanged = $derived(isDefaultState(lab));
	const rows = $derived(contrastRows(theme, hue));
	const failing = $derived(rows.some((row) => !row.ok));

	function reset() {
		hue = DEFAULT_STATE.hue;
		radiusMd = DEFAULT_STATE.radiusMd;
		density = DEFAULT_STATE.density;
		font = DEFAULT_STATE.font;
		theme = DEFAULT_STATE.theme;
		preset = DEFAULT_STATE.preset;
		corners = DEFAULT_STATE.corners;
	}

	function setHue(value: string) {
		const n = Number(value);
		// an empty box while typing is not a hue yet: leave the last one
		if (value.trim() !== '' && Number.isFinite(n)) hue = clampHue(n);
	}

	function setRadius(value: string) {
		const n = Number(value);
		if (value.trim() !== '' && Number.isFinite(n)) radiusMd = clampRadius(n);
	}

	const densityOptions: SegmentedOption<LabDensity>[] = $derived([
		{ value: 'standard', label: m['themeLab.density.standard']() },
		{ value: 'compact', label: m['themeLab.density.compact']() },
		{ value: 'touch', label: m['themeLab.density.touch']() }
	]);
	const themeOptions: SegmentedOption<LabTheme>[] = $derived([
		{ value: 'light', label: m['themeLab.theme.light']() },
		{ value: 'dark', label: m['themeLab.theme.dark']() }
	]);
	const presetOptions: SegmentedOption<LabPreset>[] = $derived([
		{ value: 'standard', label: m['themeLab.preset.standard']() },
		{ value: 'control-room', label: m['themeLab.preset.controlRoom']() }
	]);
	const cornerOptions: SegmentedOption<LabCorners>[] = $derived([
		{ value: 'sharp', label: m['themeLab.corners.sharp']() },
		{ value: 'round', label: m['themeLab.corners.round']() }
	]);

	const fontLabels: Record<LabFontId, () => string> = {
		system: () => m['themeLab.font.system'](),
		gothic: () => m['themeLab.font.gothic'](),
		mincho: () => m['themeLab.font.mincho'](),
		rounded: () => m['themeLab.font.rounded'](),
		mono: () => m['themeLab.font.mono']()
	};

	const contrastLabels: Record<ContrastId, () => string> = {
		onPrimary: () => m['themeLab.contrast.onPrimary'](),
		onPrimaryHover: () => m['themeLab.contrast.onPrimaryHover'](),
		onAccent: () => m['themeLab.contrast.onAccent'](),
		primaryText: () => m['themeLab.contrast.primaryText'](),
		danger: () => m['themeLab.contrast.danger'](),
		warning: () => m['themeLab.contrast.warning'](),
		success: () => m['themeLab.contrast.success'](),
		info: () => m['themeLab.contrast.info']()
	};

	// --- export ---------------------------------------------------------
	let exportNote = $state('');

	async function copyCss() {
		exportNote = (await copyText(css))
			? m['themeLab.export.copied']()
			: m['themeLab.export.copyFailed']();
	}

	function saveCss() {
		const blob = new Blob([css], { type: 'text/css' });
		const url = URL.createObjectURL(blob);
		try {
			const a = document.createElement('a');
			a.href = url;
			a.download = 'banto-theme.css';
			document.body.appendChild(a);
			a.click();
			document.body.removeChild(a);
		} finally {
			URL.revokeObjectURL(url);
		}
	}

	// --- preview samples ------------------------------------------------
	const badges: StatusBadgeVariant[] = ['neutral', 'success', 'warning', 'danger', 'info'];
	const badgeLabels: Record<StatusBadgeVariant, () => string> = {
		neutral: () => m['themeLab.preview.badge.neutral'](),
		success: () => m['themeLab.preview.badge.success'](),
		warning: () => m['themeLab.preview.badge.warning'](),
		danger: () => m['themeLab.preview.badge.danger'](),
		info: () => m['themeLab.preview.badge.info']()
	};

	let dueDate = $state<string | null>('2026-11-07');
	const dateMessages = dateInputMessages();
	let view = $state('list');
	const viewOptions: SegmentedOption[] = $derived([
		{ value: 'list', label: m['themeLab.preview.segmentList']() },
		{ value: 'card', label: m['themeLab.preview.segmentCard']() }
	]);

	// The toasts are the real `@banto/ui` ToastHost over a store of their own
	// (not the app's), kept inside the stage: `contain: layout` on the stage
	// makes it the containing block of the host's `position: fixed`.
	const toastStore = createToastStore();
	function showToasts() {
		for (const toast of [...toastStore.toasts]) toastStore.dismiss(toast.id);
		const sticky = { durationMs: 0 };
		toastStore.push('success', m['themeLab.preview.toast.success'](), sticky);
		toastStore.push('error', m['themeLab.preview.toast.error'](), sticky);
		toastStore.push('warning', m['themeLab.preview.toast.warning'](), sticky);
		toastStore.push('info', m['themeLab.preview.toast.info'](), sticky);
	}
	// onMount, not $effect: showToasts reads the store's toasts (to clear them), so an effect would depend on what it writes.
	onMount(showToasts);

	// Tabs and the modal are the real `@banto/ui` parts. The modal is rendered
	// inside the preview element, so it takes the preview's tokens (it still
	// covers the window: it is `position: fixed`).
	let sampleTab = $state('overview');
	const sampleTabs: TabItem[] = $derived([
		{ id: 'overview', label: m['themeLab.preview.tabOverview']() },
		{ id: 'display', label: m['themeLab.preview.tabDisplay']() }
	]);
	let modalOpen = $state(false);

	// State steps (#1068): the five fills as lamps, each with its name - the
	// colour is never the only sign.
	type StateStep = 'neutral' | 'success' | 'caution' | 'warning' | 'danger';
	const stateSteps: StateStep[] = ['neutral', 'success', 'caution', 'warning', 'danger'];
	const stateLabels: Record<StateStep, () => string> = {
		neutral: () => m['themeLab.preview.state.neutral'](),
		success: () => m['themeLab.preview.state.success'](),
		caution: () => m['themeLab.preview.state.caution'](),
		warning: () => m['themeLab.preview.state.warning'](),
		danger: () => m['themeLab.preview.state.danger']()
	};

	interface Row {
		code: string;
		name: string;
		qty: number;
		state: string;
		tone: CellTone;
	}
	// Row tone (#1069): the rows are painted by their state, which the state
	// column also says in words.
	const gridRows: Row[] = $derived([
		{ code: 'A-100', name: 'M8', qty: 120, state: stateLabels.success(), tone: 'success' },
		{ code: 'B-200', name: 'M10', qty: 48, state: stateLabels.warning(), tone: 'warning' },
		{ code: 'C-300', name: 'M12', qty: 7, state: stateLabels.danger(), tone: 'danger' }
	]);
	const gridColumns = $derived(
		columnsFromSchema<Row>(
			{
				fields: [
					{ name: 'code', label: m['themeLab.preview.gridCode'](), type: 'text', readonly: true },
					{ name: 'name', label: m['themeLab.preview.gridName'](), type: 'text', readonly: true },
					{ name: 'qty', label: m['themeLab.preview.gridQty'](), type: 'number', readonly: true },
					{ name: 'state', label: m['themeLab.preview.gridState'](), type: 'text', readonly: true }
				]
			},
			{ messages: columnValidationMessages() }
		)
	);
</script>

<div class="page">
	<PageHeader hideTitle title={m['nav.themeLab']()} description={m['themeLab.intro']()} />
	<!-- [scaffold:dock] begin -->
	<SurfaceCard
		title={m['themeLab.workspace.linkTitle']()}
		description={m['themeLab.workspace.linkHint']()}
	>
		<a class="banto-btn banto-btn--secondary" href={resolve('theme-lab/workspace')}>
			{m['themeLab.workspace.linkOpen']()}
		</a>
	</SurfaceCard>
	<!-- [scaffold:dock] end -->

	<div class="lab">
		<div class="side">
			<SurfaceCard title={m['themeLab.controls.heading']()}>
				<div class="controls">
					<div class="knob">
						<span id="theme-lab-preset-label">{m['themeLab.preset.label']()}</span>
						<SegmentedControl
							options={presetOptions}
							bind:value={preset}
							name="theme-lab-preset"
							labelledby="theme-lab-preset-label"
						/>
						<span class="hint">{m['themeLab.preset.hint']()}</span>
					</div>

					<div class="knob">
						<label for="theme-lab-hue-number">{m['themeLab.hue.label']()}</label>
						<div class="knob-row">
							<input
								type="range"
								min="0"
								max="359"
								step="1"
								value={hue}
								disabled={controlRoom}
								aria-label={m['themeLab.hue.slider']()}
								oninput={(event) => setHue(event.currentTarget.value)}
								data-testid="theme-lab-hue-slider"
							/>
							<input
								id="theme-lab-hue-number"
								class="banto-input number"
								type="number"
								min="0"
								max="359"
								step="1"
								value={hue}
								disabled={controlRoom}
								oninput={(event) => setHue(event.currentTarget.value)}
								data-testid="theme-lab-hue"
							/>
						</div>
						<span class="hint">
							{controlRoom ? m['themeLab.hue.fixed']() : m['themeLab.hue.hint']()}
						</span>
					</div>

					{#if controlRoom}
						<div class="knob">
							<span id="theme-lab-corners-label">{m['themeLab.corners.label']()}</span>
							<SegmentedControl
								options={cornerOptions}
								bind:value={corners}
								name="theme-lab-corners"
								labelledby="theme-lab-corners-label"
							/>
							<span class="hint">
								{m['themeLab.radius.value']({ sm: radii.sm, md: radii.md, lg: radii.lg })}
							</span>
							<span class="hint">{m['themeLab.corners.hint']()}</span>
						</div>
					{/if}

					<div class="knob" hidden={controlRoom}>
						<label for="theme-lab-radius">{m['themeLab.radius.label']()}</label>
						<div class="knob-row">
							<input
								id="theme-lab-radius"
								type="range"
								min="0"
								max={MAX_RADIUS_MD}
								step="1"
								value={radiusMd}
								aria-label={m['themeLab.radius.slider']()}
								oninput={(event) => setRadius(event.currentTarget.value)}
								data-testid="theme-lab-radius"
							/>
						</div>
						<span class="hint">
							{m['themeLab.radius.value']({ sm: radii.sm, md: radii.md, lg: radii.lg })}
						</span>
					</div>

					<div class="knob">
						<span id="theme-lab-density-label">{m['themeLab.density.label']()}</span>
						<SegmentedControl
							options={densityOptions}
							bind:value={density}
							name="theme-lab-density"
							labelledby="theme-lab-density-label"
						/>
						<span class="hint">{m['themeLab.density.hint']()}</span>
					</div>

					<div class="knob">
						<label for="theme-lab-font">{m['themeLab.font.label']()}</label>
						<select id="theme-lab-font" class="banto-input" bind:value={font}>
							{#each LAB_FONTS as option (option.id)}
								<option value={option.id}>{fontLabels[option.id]()}</option>
							{/each}
						</select>
						<span class="hint">{m['themeLab.font.hint']()}</span>
					</div>

					<div class="knob">
						<span id="theme-lab-theme-label">{m['themeLab.theme.label']()}</span>
						<SegmentedControl
							options={themeOptions}
							bind:value={theme}
							name="theme-lab-theme"
							labelledby="theme-lab-theme-label"
						/>
					</div>

					<div>
						<button type="button" class="banto-btn banto-btn--secondary" onclick={reset}>
							{m['themeLab.reset']()}
						</button>
					</div>
				</div>
			</SurfaceCard>

			<SurfaceCard
				title={m['themeLab.contrast.heading']()}
				description={m['themeLab.contrast.caption']()}
			>
				<ul class="contrast" data-testid="theme-lab-contrast">
					{#each rows as row (row.id)}
						<li>
							<span class="contrast-label">{contrastLabels[row.id]()}</span>
							<span class="contrast-ratio">{row.ratio.toFixed(1)}:1</span>
							<StatusBadge
								variant={row.ok ? 'success' : 'danger'}
								label={row.ok ? m['themeLab.contrast.pass']() : m['themeLab.contrast.fail']()}
							/>
						</li>
					{/each}
				</ul>
				{#if controlRoom}
					<p class="hint" data-testid="theme-lab-contrast-preset-note">
						{m['themeLab.contrast.presetNote']()}
					</p>
				{/if}
				<p
					class="contrast-note"
					class:warn={failing}
					role="status"
					data-testid="theme-lab-contrast-note"
				>
					{failing ? m['themeLab.contrast.warn']() : m['themeLab.contrast.allPass']()}
				</p>
			</SurfaceCard>

			<SurfaceCard
				title={m['themeLab.export.heading']()}
				description={m['themeLab.export.caption']()}
			>
				<div class="export">
					{#if unchanged}
						<p class="hint" data-testid="theme-lab-export-default">
							{m['themeLab.export.default']()}
						</p>
					{/if}
					<!-- A scrollable region must be reachable by keyboard (axe: scrollable-region-focusable). -->
					<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
					<pre
						class="code"
						tabindex="0"
						aria-label={m['themeLab.export.codeLabel']()}
						data-testid="theme-lab-css"><code>{css}</code></pre>
					<div class="export-actions">
						<button type="button" class="banto-btn banto-btn--primary" onclick={copyCss}>
							{m['themeLab.export.copy']()}
						</button>
						<button type="button" class="banto-btn banto-btn--secondary" onclick={saveCss}>
							{m['themeLab.export.save']()}
						</button>
					</div>
					<p class="hint" role="status">{exportNote}</p>
				</div>
			</SurfaceCard>
		</div>

		<section class="stage" aria-labelledby="theme-lab-preview-heading">
			<h2 id="theme-lab-preview-heading" class="stage-heading">
				{m['themeLab.preview.heading']()}
			</h2>
			<div
				class="preview"
				role="group"
				aria-label={m['themeLab.preview.region']()}
				data-theme={theme}
				data-banto-preset={controlRoom ? 'control-room' : 'standard'}
				data-banto-density={density === 'standard' ? undefined : density}
				style={previewStyle(lab)}
				data-testid="theme-lab-preview"
			>
				<section>
					<h3>{m['themeLab.preview.buttons']()}</h3>
					<div class="row">
						<button type="button" class="banto-btn banto-btn--primary">{m['common.save']()}</button>
						<button type="button" class="banto-btn banto-btn--secondary">
							{m['common.cancel']()}
						</button>
						<button type="button" class="banto-btn banto-btn--ghost">{m['common.close']()}</button>
						<button type="button" class="banto-btn banto-btn--danger">
							{m['themeLab.preview.delete']()}
						</button>
					</div>
				</section>

				<section>
					<h3>{m['themeLab.preview.badges']()}</h3>
					<div class="row">
						{#each badges as variant (variant)}
							<StatusBadge {variant} label={badgeLabels[variant]()} />
						{/each}
					</div>
				</section>

				<section>
					<h3>{m['themeLab.preview.inputs']()}</h3>
					<div class="fields">
						<div class="field">
							<label for="theme-lab-sample-name">{m['themeLab.preview.inputLabel']()}</label>
							<input
								id="theme-lab-sample-name"
								class="banto-input"
								type="text"
								value={m['themeLab.preview.inputValue']()}
							/>
						</div>
						<div class="field">
							<label for="theme-lab-sample-date">{m['themeLab.preview.dateLabel']()}</label>
							<DateInput
								id="theme-lab-sample-date"
								bind:value={dueDate}
								locale={formatLocale()}
								messages={dateMessages}
							/>
						</div>
						<div class="field">
							<span id="theme-lab-sample-view">{m['themeLab.preview.segmentLabel']()}</span>
							<SegmentedControl
								options={viewOptions}
								bind:value={view}
								name="theme-lab-sample-view"
								labelledby="theme-lab-sample-view"
							/>
						</div>
					</div>
				</section>

				<section>
					<h3>{m['themeLab.preview.tabs']()}</h3>
					<Tabs tabs={sampleTabs} bind:value={sampleTab} label={m['themeLab.preview.tabs']()}>
						{#snippet panel(id)}
							<p class="card-body tab-body">
								{id === 'overview'
									? m['themeLab.preview.tabOverviewBody']()
									: m['themeLab.preview.tabDisplayBody']()}
							</p>
						{/snippet}
					</Tabs>
				</section>

				<section>
					<h3>{m['themeLab.preview.card']()}</h3>
					<div class="cards">
						<SurfaceCard title={m['themeLab.preview.cardTitle']()}>
							<p class="card-body">{m['themeLab.preview.cardBody']()}</p>
						</SurfaceCard>
						<SurfaceCard
							title={m['themeLab.preview.cardLongTitle']()}
							description={m['themeLab.preview.cardLongDescription']()}
						>
							<p class="card-body">{m['themeLab.preview.cardBody']()}</p>
						</SurfaceCard>
					</div>
				</section>

				<section>
					<h3>{m['themeLab.preview.plate']()}</h3>
					<section class="custom-panel" data-testid="theme-lab-title-plate">
						<h4 class="banto-title-plate banto-title-plate--rule">
							<span class="banto-title-plate__text">{m['themeLab.preview.plateTitle']()}</span>
						</h4>
						<p class="card-body">{m['themeLab.preview.plateBody']()}</p>
					</section>
				</section>

				<section>
					<h3>{m['themeLab.preview.states']()}</h3>
					<ul class="states">
						{#each stateSteps as step (step)}
							<li>
								<span class="lamp" data-state={step} aria-hidden="true"></span>
								{stateLabels[step]()}
							</li>
						{/each}
					</ul>
				</section>

				<section>
					<h3>{m['themeLab.preview.modal']()}</h3>
					<div class="row">
						<button
							type="button"
							class="banto-btn banto-btn--secondary"
							onclick={() => (modalOpen = true)}
							data-testid="theme-lab-modal-open"
						>
							{m['themeLab.preview.modalOpen']()}
						</button>
					</div>
					<Modal
						open={modalOpen}
						title={m['themeLab.preview.modalTitle']()}
						messages={{ overlayClose: () => m['common.close']() }}
						onclose={() => (modalOpen = false)}
					>
						<p class="card-body">{m['themeLab.preview.modalBody']()}</p>
						<div class="row modal-actions">
							<button
								type="button"
								class="banto-btn banto-btn--secondary"
								onclick={() => (modalOpen = false)}
							>
								{m['common.cancel']()}
							</button>
							<button
								type="button"
								class="banto-btn banto-btn--primary"
								onclick={() => (modalOpen = false)}
							>
								{m['themeLab.preview.modalApply']()}
							</button>
						</div>
					</Modal>
				</section>

				<section>
					<h3>{m['themeLab.preview.grid']()}</h3>
					<div class="grid-frame">
						<!-- No rowHeight: BantoGrid follows --banto-grid-row-height, which
						     the preview's density sets (#692). -->
						<BantoGrid
							rows={gridRows}
							columns={gridColumns}
							getRowId={(row) => row.code}
							rowTone={(row) => row.tone}
							messages={gridMessages()}
						/>
					</div>
				</section>

				<section>
					<div class="heading-row">
						<h3>{m['themeLab.preview.toasts']()}</h3>
						<button
							type="button"
							class="banto-btn banto-btn--ghost banto-btn--sm"
							onclick={showToasts}
						>
							{m['themeLab.preview.toastsShow']()}
						</button>
					</div>
					<div class="toast-stage">
						<ToastHost store={toastStore} messages={{ toastClose: () => m['common.close']() }} />
					</div>
				</section>
				<!-- [scaffold:charts] begin -->
				<section>
					<h3>{m['themeLab.charts.heading']()}</h3>
					<p class="hint">{m['themeLab.charts.caption']()}</p>
					<ThemeLabCharts />
				</section>
				<!-- [scaffold:charts] end -->
			</div>
		</section>
	</div>
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	/* Knobs, contrast and export on the left; the preview takes the rest and
	   stacks under them on a narrow screen. */
	.lab {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--banto-space-4);
		align-items: start;
	}

	@media (min-width: 1100px) {
		.lab {
			grid-template-columns: minmax(18rem, 22rem) minmax(0, 1fr);
		}
	}

	.side {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
		min-width: 0;
	}

	.controls {
		display: flex;
		flex-direction: column;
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

	.knob-row input[type='range'] {
		flex: 1;
		min-width: 0;
		accent-color: var(--banto-primary);
	}

	.number {
		width: 5rem;
	}

	.hint {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.contrast {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.contrast li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto;
		align-items: center;
		gap: var(--banto-space-3);
		font-size: var(--banto-font-size-sm);
	}

	.contrast-ratio {
		font-variant-numeric: tabular-nums;
	}

	.contrast-note {
		margin: var(--banto-space-3) 0 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.contrast-note.warn {
		color: var(--banto-danger);
		font-weight: 600;
	}

	.export {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.code {
		margin: 0;
		padding: var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface-subtle);
		overflow-x: auto;
		font-family: ui-monospace, 'SF Mono', Consolas, monospace;
		font-size: var(--banto-font-size-sm);
		white-space: pre;
	}

	.export-actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
	}

	.stage {
		min-width: 0;
	}

	.stage-heading {
		margin: 0 0 var(--banto-space-2);
		font-size: var(--banto-font-size-base);
	}

	/* The scoped theme: this element has its own data-theme, density and the
	   variables (inline style), so everything inside follows them while the
	   shell does not. Its own surface, text, font and size are set here because
	   <body> would otherwise supply the outer ones. */
	.preview {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-5);
		padding: var(--banto-space-4);
		background: var(--banto-bg);
		color: var(--banto-text);
		font-family: var(--banto-font-family);
		font-size: var(--banto-font-size);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		min-width: 0;
	}

	.custom-panel {
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		background: var(--banto-surface);
		overflow: hidden;
	}

	.custom-panel h4 {
		margin: 0;
		font-size: var(--banto-font-size-base);
	}

	.custom-panel p {
		margin: 0;
		padding: var(--banto-space-3);
	}

	.preview h3 {
		margin: 0 0 var(--banto-space-2);
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2);
	}

	.heading-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-2);
		margin-bottom: var(--banto-space-2);
	}

	.heading-row h3 {
		margin: 0;
	}

	.fields {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr));
		gap: var(--banto-space-3);
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
		font-size: var(--banto-font-size-sm);
	}

	.card-body {
		margin: 0;
	}

	.tab-body {
		padding-top: var(--banto-space-3);
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(16rem, 100%), 1fr));
		gap: var(--banto-space-3);
		align-items: start;
	}

	.states {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2) var(--banto-space-5);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.states li {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
	}

	/* A lamp: the fill tokens carry no text (3:1 on the surface, #1068). */
	.lamp {
		flex: none;
		width: 0.9em;
		height: 0.9em;
		border-radius: 50%;
		background: var(--banto-neutral-fill);
	}

	.lamp[data-state='success'] {
		background: var(--banto-success-fill);
	}

	.lamp[data-state='caution'] {
		background: var(--banto-caution-fill);
	}

	.lamp[data-state='warning'] {
		background: var(--banto-warning-fill);
	}

	.lamp[data-state='danger'] {
		background: var(--banto-danger-fill);
	}

	.modal-actions {
		justify-content: flex-end;
		margin-top: var(--banto-space-4);
	}

	/* The grid scrolls inside a fixed height (a part's shape, conventions §9). */
	.grid-frame {
		height: 15rem;
	}

	/* `contain: layout` makes the stage the containing block of ToastHost's
	   `position: fixed`, so the toasts sit in the stage, not in the window. */
	.toast-stage {
		position: relative;
		contain: layout;
		min-height: 15rem;
		border: var(--banto-border-width) dashed var(--banto-border);
		border-radius: var(--banto-radius-md);
	}
</style>
