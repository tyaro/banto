<script lang="ts">
	/**
	 * 外観・言語カテゴリ（choiapp-feedback-2026-09 §3）: テーマ / 言語 /
	 * ナビゲーション（サイドバー / ドック / メニューバー、nav-launcher-plan.md §3・
	 * nav-menubar-plan.md §3）/
	 * キオスク / ウィンドウ効果(vibrancy)。`+page.svelte` の
	 * `<section id="appearance">` ラッパーから描画される（settings-split
	 * refactor: markup/state/CSS の移動のみ、挙動は変えない）。
	 */
	import type { Component } from 'svelte';
	import type { ThemeDensity, ThemePreset } from '@banto/theme';
	import {
		AppWindow,
		Check,
		Languages,
		MonitorPlay,
		Palette,
		PanelBottom,
		PanelLeft,
		PanelRight,
		PanelTop,
		PanelsTopLeft,
		Rows3,
		Sparkles,
		Rows4,
		Pointer
	} from '@lucide/svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { locales, type Locale } from '#lib/paraglide/runtime.js';
	import {
		addedLanguageChoices,
		chosenLanguage,
		trialLanguage
	} from '#lib/banto/displayLanguage.js';
	import { selectedLanguage, switchLanguage } from '#lib/banto/locale.js';
	import { Button, SegmentedControl, SurfaceCard, type SegmentedOption } from '@banto/ui';
	import {
		LAUNCHER_OPACITY_MAX,
		LAUNCHER_OPACITY_MIN,
		LAUNCHER_OPACITY_STEP,
		settings,
		type FormPresentation,
		type LauncherPosition,
		type NavLayout
	} from '#lib/settings.svelte.js';
	import { applyVibrancy, getVibrancyStatus, type VibrancyStatus } from '#lib/banto/vibrancy.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isAdmin } from '#lib/permissions.js';
	import { errorMessage, tauri } from './shared';
	import { canEditLoginNotice } from '#lib/banto/loginNotice.js';
	import LoginNoticeCard from './LoginNoticeCard.svelte';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	// M12 preset axis (standard/glass), orthogonal to light/dark (which is
	// switched from the header's sun/moon button, not on this page).
	const presets: { value: ThemePreset; label: string }[] = [
		{ value: 'standard', label: m['settings.presetStandard']() },
		{ value: 'glass', label: m['settings.presetGlass']() },
		{ value: 'control-room', label: m['settings.presetControlRoom']() }
	];

	// Density axis (visual-refresh-design.md §4.3), orthogonal to
	// theme/preset. settings.setThemeDensity() persistence is unchanged -
	// this page only adds the picker UI (a SegmentedControl, #556).
	const densities: SegmentedOption<ThemeDensity>[] = [
		{ value: 'standard', label: m['settings.densityStandard'](), icon: Rows3 },
		{ value: 'compact', label: m['settings.densityCompact'](), icon: Rows4 },
		{ value: 'touch', label: m['settings.densityTouch'](), icon: Pointer }
	];

	// How a resource's detail / create form opens: drawer (default) or dialog.
	const formPresentations: SegmentedOption<FormPresentation>[] = [
		{ value: 'drawer', label: m['settings.formPresentationDrawer'](), icon: PanelRight },
		{ value: 'dialog', label: m['settings.formPresentationDialog'](), icon: AppWindow }
	];

	// Navigation layout (nav-launcher-plan.md §3, D1: shown as "Dock", the
	// value is 'launcher'). The opacity slider only matters for the dock.
	const navLayouts: { value: NavLayout; label: string; icon: Component }[] = [
		{ value: 'sidebar', label: m['settings.navLayoutSidebar'](), icon: PanelLeft },
		{ value: 'launcher', label: m['settings.navLayoutLauncher'](), icon: PanelBottom },
		// nav-menubar-plan.md §3: the links in the header row; no sub-settings.
		{ value: 'menubar', label: m['settings.navLayoutMenubar'](), icon: PanelTop }
	];

	// The dock's screen edge (D4); <=900px is always the bottom tab bar (D5).
	// A SegmentedControl (#556), like the density.
	const launcherPositions: SegmentedOption<LauncherPosition>[] = [
		{ value: 'top', label: m['settings.launcherPositionTop'](), icon: PanelTop },
		{ value: 'bottom', label: m['settings.launcherPositionBottom'](), icon: PanelBottom },
		{ value: 'left', label: m['settings.launcherPositionLeft'](), icon: PanelLeft },
		{ value: 'right', label: m['settings.launcherPositionRight'](), icon: PanelRight }
	];

	// Ids for the headings that name the segmented controls (aria-labelledby).
	const uid = $props.id();
	const densityHeadingId = `${uid}-density`;
	const formPresentationHeadingId = `${uid}-form-presentation`;
	const launcherPositionHeadingId = `${uid}-launcher-position`;

	// --- i18n layer ② (ADR-0005): the language picker ---------
	// Locale labels are shown in each language's OWN native name (日本語 /
	// English) rather than translated - a picker reads better when each option
	// names itself, so these two keys hold the same value in en.json and ja.json.
	// After them come the languages an administrator added and published
	// (Issue #1266), under the name the administrator gave them - plain text.
	// `selectedLanguage()` is the language this page load is shown in; changing
	// it goes through `switchLanguage()` (locale.ts), not Paraglide's
	// `setLocale()`, which knows neither the added languages nor a switch that
	// leaves its own locale unchanged. It writes localStorage, saves to the M12
	// provider (the only place the account's `ui.locale` is written; the save
	// is waited for, capped at about 2 s) and then reloads so every screen
	// re-renders in the new language.
	const localeLabels: Record<Locale, () => string> = {
		ja: m['settings.languageJa'],
		en: m['settings.languageEn']
	};
	const addedLanguages = addedLanguageChoices();
	// The chosen added language cannot be used now (unpublished, removed, ...), so
	// the picker already shows the standard language in its place - and choosing
	// that one again is no `change`. The button below the picker makes it the
	// choice; left alone, the added language comes back once it can be used.
	const shownCode = selectedLanguage();
	// This tab tries a language out (ADR-0044 "試し表示"): the picker shows the
	// stored choice, which the trial did not touch, and cannot be used until the
	// trial is ended - so the language being tried is never saved from here.
	const trial = trialLanguage();
	const unavailableCode =
		trial !== null || chosenLanguage() === shownCode ? null : chosenLanguage();
	const shownName = localeLabels[shownCode as Locale]?.() ?? shownCode;
	let keepingShown = $state(false);

	function keepShownLanguage(): void {
		keepingShown = true;
		void switchLanguage(shownCode).finally(() => (keepingShown = false));
	}

	// --- M12: window vibrancy (Tauri only, admin only, Windows only) --------
	// The whole section renders only when `vibrancy_status()` reports
	// `supported: true` (spec §11.3: capability-hide, don't grey out).
	let vibrancyStatus = $state<VibrancyStatus | null>(null);
	let applyingVibrancy = $state(false);

	$effect(() => {
		if (!tauri || !isAdmin(sessionStore.role)) return;
		void (async () => {
			try {
				vibrancyStatus = await getVibrancyStatus();
			} catch {
				// An older backend without the command (Phase A not deployed
				// yet) or any failure: keep the section hidden, never broken.
				vibrancyStatus = null;
			}
		})();
	});

	async function toggleVibrancy(event: Event): Promise<void> {
		const input = event.currentTarget as HTMLInputElement;
		const next = input.checked;
		applyingVibrancy = true;
		try {
			const enabled = await applyVibrancy(next);
			if (vibrancyStatus) vibrancyStatus = { ...vibrancyStatus, enabled };
		} catch (err) {
			notify('error', errorMessage(err));
			input.checked = vibrancyStatus?.enabled ?? false;
		} finally {
			applyingVibrancy = false;
		}
	}
</script>

<div class="settings-grid">
	<SurfaceCard>
		<div class="card-head">
			<Palette size={20} aria-hidden="true" />
			<div>
				<h3>{m['settings.themeHeading']()}</h3>
				<p>{m['settings.themeDesc']()}</p>
			</div>
		</div>

		<h4>{m['settings.presetHeading']()}</h4>
		<div
			class="options preset-options"
			role="radiogroup"
			aria-label={m['settings.presetGroupAria']()}
		>
			{#each presets as preset (preset.value)}
				<label class={['theme-option', { selected: settings.themePreset === preset.value }]}>
					<input
						type="radio"
						name="theme-preset"
						value={preset.value}
						checked={settings.themePreset === preset.value}
						onchange={() => settings.setThemePreset(preset.value)}
					/>
					<!-- control-room: the swatch carries the preset itself (with a
					     data-theme, so the roles re-derive there) and shows its real colours. -->
					<span
						class="preset-preview"
						data-preset={preset.value}
						data-theme={preset.value === 'control-room' ? 'dark' : undefined}
						data-banto-preset={preset.value === 'control-room' ? 'control-room' : undefined}
						aria-hidden="true"
					></span>
					{preset.label}
					{#if settings.themePreset === preset.value}
						<Check size={14} aria-hidden="true" />
					{/if}
				</label>
			{/each}
		</div>

		<h4 id={densityHeadingId}>{m['settings.densityHeading']()}</h4>
		<SegmentedControl
			options={densities}
			value={settings.themeDensity}
			name="density"
			labelledby={densityHeadingId}
			onchange={(value) => settings.setThemeDensity(value)}
		/>

		<h4 id={formPresentationHeadingId}>{m['settings.formPresentationHeading']()}</h4>
		<SegmentedControl
			options={formPresentations}
			value={settings.formPresentation}
			name="form-presentation"
			labelledby={formPresentationHeadingId}
			onchange={(value) => settings.setFormPresentation(value)}
		/>
		<p class="note">{m['settings.formPresentationNote']()}</p>

		<p class="note">
			{m['settings.themeNote']()}
		</p>
	</SurfaceCard>

	<SurfaceCard>
		<div class="card-head">
			<PanelsTopLeft size={20} aria-hidden="true" />
			<div>
				<h3>{m['settings.navLayoutHeading']()}</h3>
				<p>{m['settings.navLayoutDesc']()}</p>
			</div>
		</div>

		<div
			class="options nav-layout-options"
			role="radiogroup"
			aria-label={m['settings.navLayoutGroupAria']()}
		>
			{#each navLayouts as layout (layout.value)}
				{const LayoutIcon = $derived(layout.icon)}
				<label class={['theme-option', { selected: settings.navLayout === layout.value }]}>
					<input
						type="radio"
						name="nav-layout"
						value={layout.value}
						checked={settings.navLayout === layout.value}
						onchange={() => settings.setNavLayout(layout.value)}
					/>
					<span class="nav-layout-preview" data-nav-layout={layout.value} aria-hidden="true">
						<span class="preview-nav"></span>
					</span>
					<LayoutIcon size={14} aria-hidden="true" />{layout.label}
					{#if settings.navLayout === layout.value}
						<Check size={14} aria-hidden="true" />
					{/if}
				</label>
			{/each}
		</div>

		{#if settings.navLayout === 'launcher'}
			<h4 id={launcherPositionHeadingId}>{m['settings.launcherPositionHeading']()}</h4>
			<SegmentedControl
				options={launcherPositions}
				value={settings.launcherPosition}
				name="launcher-position"
				labelledby={launcherPositionHeadingId}
				onchange={(value) => settings.setLauncherPosition(value)}
			/>

			<div class="launcher-opacity">
				<label class="field">
					<span class="launcher-opacity-label">
						{m['settings.launcherOpacityLabel']()}
						<span class="launcher-opacity-value">
							{m['settings.launcherOpacityValue']({ value: settings.launcherOpacity })}
						</span>
					</span>
					<input
						type="range"
						min={LAUNCHER_OPACITY_MIN}
						max={LAUNCHER_OPACITY_MAX}
						step={LAUNCHER_OPACITY_STEP}
						value={settings.launcherOpacity}
						oninput={(event) => settings.previewLauncherOpacity(event.currentTarget.valueAsNumber)}
						onchange={(event) => settings.setLauncherOpacity(event.currentTarget.valueAsNumber)}
					/>
				</label>
				<!-- D7 preview: the dock sits at the bottom edge of this page where its
				     see-through is hard to judge, so a sample bar over striped
				     "content" follows the slider. The token is overridden on the
				     preview itself (the root's --banto-shell-launcher-bg is computed
				     at :root and cannot be re-resolved here). -->
				<span
					class="launcher-preview"
					style:--banto-shell-launcher-opacity="{settings.launcherOpacity}%"
					aria-hidden="true"
				>
					<span class="launcher-preview-bar">
						<span></span>
						<span></span>
						<span></span>
					</span>
				</span>
			</div>
			<p class="note launcher-opaque-note">{m['settings.launcherOpaqueNote']()}</p>
		{/if}
	</SurfaceCard>

	<SurfaceCard>
		<div class="card-head">
			<Languages size={20} aria-hidden="true" />
			<div>
				<h3>{m['settings.languageHeading']()}</h3>
				<p>{m['settings.languageDesc']()}</p>
			</div>
		</div>

		<label class="banto-field banto-field--stacked">
			<select
				class="banto-field-control"
				value={shownCode}
				disabled={trial !== null}
				aria-describedby={trial !== null ? 'settings-language-trial' : undefined}
				data-testid="settings-language"
				onchange={(event) => void switchLanguage(event.currentTarget.value)}
			>
				{#each locales as loc (loc)}
					<option value={loc}>{localeLabels[loc]()}</option>
				{/each}
				{#each addedLanguages as language (language.code)}
					<option value={language.code}>{language.name}</option>
				{/each}
			</select>
			<span class="banto-field-label">{m['settings.languageLabel']()}</span>
		</label>

		{#if trial !== null}
			<p class="note" id="settings-language-trial" data-testid="settings-language-trial">
				{m['settings.languageTrial']({ name: trial.name })}
			</p>
		{/if}

		{#if unavailableCode !== null}
			<p class="note">
				{m['settings.languageUnavailable']({ code: unavailableCode, shown: shownName })}
			</p>
			<div>
				<Button variant="secondary" onclick={keepShownLanguage} loading={keepingShown}>
					{m['settings.languageKeepShown']({ shown: shownName })}
				</Button>
			</div>
		{/if}

		<p class="note">
			{m['settings.languageNote']()}
		</p>
	</SurfaceCard>

	<SurfaceCard>
		<div class="card-head">
			<MonitorPlay size={20} aria-hidden="true" />
			<div>
				<h3>{m['settings.kioskHeading']()}</h3>
				<p>{m['settings.kioskDesc']()}</p>
			</div>
		</div>
		<label class="banto-switch-field">
			<input
				type="checkbox"
				role="switch"
				class="banto-switch"
				checked={settings.kiosk}
				onchange={(event) => settings.setKiosk(event.currentTarget.checked)}
			/>
			{m['settings.kioskToggle']()}
		</label>
	</SurfaceCard>

	{#if isAdmin(sessionStore.role) && canEditLoginNotice()}
		<LoginNoticeCard />
	{/if}

	{#if tauri && isAdmin(sessionStore.role) && vibrancyStatus?.supported}
		<SurfaceCard>
			<div class="card-head">
				<Sparkles size={20} aria-hidden="true" />
				<div>
					<h3>{m['settings.vibrancyHeading']()}</h3>
					<p>{m['settings.vibrancyDesc']()}</p>
				</div>
			</div>
			<label class="banto-switch-field">
				<input
					type="checkbox"
					role="switch"
					class="banto-switch"
					checked={vibrancyStatus.enabled}
					disabled={applyingVibrancy}
					onchange={toggleVibrancy}
				/>
				{m['settings.vibrancyToggle']()}
			</label>
			<p class="note">
				{m['settings.vibrancyNote']()}
			</p>
		</SurfaceCard>
	{/if}
</div>
