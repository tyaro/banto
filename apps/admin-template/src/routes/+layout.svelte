<script lang="ts">
	import '../app.css';
	import { refuseStrayFileDrop } from '#lib/banto/fileDropGuard.js';
	import { tick, untrack } from 'svelte';
	import { refreshAll, snapshot } from '$app/navigation';
	import { page } from '$app/state';
	import { getSessionController } from '@banto/admin-core';
	import { provideFieldInputs } from '@banto/forms';
	import { bantoReady } from '#lib/banto/setup.js'; // initBanto() (+ EventProvider) before any route guard runs (spec §3, §11.1)
	import { initLocale } from '#lib/banto/locale.js'; // registers the Paraglide client strategy + syncs <html lang> (ADR-0005)
	import { settings } from '#lib/settings.svelte.js';
	import ToastHost from '#lib/components/ToastHost.svelte';
	import { toastStore } from '#lib/toast.svelte.js';
	import { watchErrorToastOwner } from '#lib/banto/errorToastOwner.js';
	import ConfirmHost from '#lib/components/ConfirmHost.svelte';
	import MessageTrialBand from '#lib/components/MessageTrialBand.svelte';
	import MessageTrialLeaving from '#lib/components/MessageTrialLeaving.svelte';
	import StartupSplash from '#lib/components/StartupSplash.svelte';
	import { messageTrial, onMessageTrialChange } from '#lib/banto/messageTrial.js';
	import { loginBrand } from '#lib/banto/loginBrand.js';
	import { documentTitle } from '#lib/documentTitle.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isStartupDeferral } from '#lib/banto/startupGate.js';
	import { provideCellEditors } from '@banto/grid-svelte';
	import FormDateInput from '#lib/components/FormDateInput.svelte';
	import CellDateInput from '#lib/components/CellDateInput.svelte';
	import FormTimeInput from '#lib/components/FormTimeInput.svelte';
	import CellTimeInput from '#lib/components/CellTimeInput.svelte';
	import FormDateTimeInput from '#lib/components/FormDateTimeInput.svelte';
	import CellDateTimeInput from '#lib/components/CellDateTimeInput.svelte';
	import FilterDateRangeInput from '#lib/components/FilterDateRangeInput.svelte';
	import {
		isNavigationSettled,
		trackFirstNavigation
	} from '#lib/banto/navigationSettled.svelte.js';

	let { children } = $props();

	// The pickers every schema form and grid below uses (date-time-pickers §5.7 /
	// §5.8, D1-a): @banto/forms and @banto/grid-svelte never import @banto/ui,
	// so the app hands them the components. A form / grid can still override
	// them with its `fieldInputs` / `cellEditors` prop.
	provideFieldInputs({ date: FormDateInput, time: FormTimeInput, datetime: FormDateTimeInput });
	provideCellEditors({
		date: CellDateInput,
		time: CellTimeInput,
		datetime: CellDateTimeInput,
		dateRange: FilterDateRangeInput
	});

	// Start theme handling (applies persisted mode, watches OS changes) and sync
	// <html lang> to the persisted locale (ADR-0005; the strategy itself is
	// registered at locale.ts import time, above, before any message renders).
	$effect(() => {
		settings.init();
		initLocale();
	});

	// Error toasts stay until dismissed (#1326): not across users. Here, not in
	// the (app) layout, which is unmounted by the logout itself.
	$effect(() => untrack(() => watchErrorToastOwner(getSessionController(), toastStore)));

	// Issue #1024: drop the static "loading" line app.html places outside the
	// app's root (so a screen reader never meets an empty document). The splash
	// or the page below takes over from here.
	$effect(() => {
		document.getElementById('banto-boot-status')?.remove();
	});

	// Issue #321: a protected route opened before startup finished was
	// deferred by its guard (`#lib/banto/startupGate.ts`) - nothing of it has
	// run. Keep the splash up instead of the error page, and re-run the loads
	// once startup has finished, so the same URL opens (or goes where the
	// guard sends it). A deferral can only come from a load started before
	// `bantoReady` resolved, so the re-run (which starts after it) clears it.
	//
	// The re-run waits until the navigation that produced the deferral has
	// COMPLETED and no other one is in flight (`isNavigationSettled()`): a
	// `refreshAll()` that starts while SvelteKit is still finishing a
	// navigation aborts it and leaves `beforeNavigate` - the unsaved-changes
	// guard - skipped (see `#lib/banto/navigationSettled.svelte.ts`). A fast
	// startup (Tauri, a local server) resolves `bantoReady` exactly then.
	// This layout is mounted by the first navigation, so it is also the one
	// that records its end for the whole app (`trackFirstNavigation`, which
	// wiring ① of `(app)/+layout.svelte` relies on too, #326).
	trackFirstNavigation();
	const startupDeferred = $derived(isStartupDeferral(page.error));
	let started = $state(false);
	void bantoReady.then(() => {
		started = true;
	});
	$effect(() => {
		if (startupDeferred && started && isNavigationSettled()) {
			void refreshAll().then(restoreDeferredScroll);
		}
	});

	// A reload keeps the scroll position: SvelteKit puts it back right after the
	// first navigation. When that navigation was deferred, only the splash is on
	// screen then and there is nothing to scroll, so the position is kept here
	// and put back once the re-run has rendered the page. A guard that sent the
	// re-run somewhere else leaves that page at its top.
	let deferredScroll: { x: number; y: number; pathname: string } | null = null;
	snapshot({
		id: 'banto-startup-scroll',
		capture: () => deferredScroll ?? { x: scrollX, y: scrollY, pathname: location.pathname },
		restore: (value: { x: number; y: number; pathname: string }) => {
			if (startupDeferred) deferredScroll = value;
		}
	});
	async function restoreDeferredScroll(): Promise<void> {
		await tick();
		if (deferredScroll === null || startupDeferred) return;
		const { x, y, pathname } = deferredScroll;
		deferredScroll = null;
		if (location.pathname === pathname) scrollTo({ left: x, top: y, behavior: 'instant' });
	}

	// Issue #219 (lan-reach-check-design §4.3, D2): the device side of the LAN
	// reach check (`/reach#t=<token>`) never touches the auth or data
	// providers - it only takes the token from the fragment and POSTs it. On
	// a LAN browser `bantoReady` first probes `/api/auth/check` and, while
	// that fails, waits for a manual reconnect on the splash; holding `/reach`
	// behind it would leave the token in the address bar and the history and
	// send nothing. So that route alone renders without waiting. It is outside
	// `(app)`, so no route guard is skipped, and every other route still waits.
	const startupIndependent = $derived(page.route.id === '/reach');

	// A language trial that was on screen ended with its session and the page is
	// waiting to be loaded again (ADR-0044 "試し表示", `messageTrial.ts` state
	// `leaving`): what is drawn still has the texts that were in preparation, so
	// the screen is hidden from that very call - `<html data-message-trial-leaving>`
	// is what `MessageTrialLeaving.svelte`'s rules hide by, set here in the
	// listener and not after a render - and the title (a screen's holds a
	// translated one) is the app's own. Nothing is unmounted: the logout's
	// sequence and a navigation under way run on until the reload.
	let leaving = $state(messageTrial().status === 'leaving');
	function hideForLeaving(): void {
		leaving = messageTrial().status === 'leaving';
		if (!leaving) return;
		document.documentElement.setAttribute('data-message-trial-leaving', '');
		document.title = loginBrand.name;
	}
	$effect(() => {
		hideForLeaving();
		return onMessageTrialChange(hideForLeaving);
	});

	// The title of each screen, here and not in the (app) layout so that a screen
	// outside it does not keep the previous one's name. An effect, so the title is
	// new before `afterNavigate`, where SvelteKit's announcer reads it. Not a
	// `$derived`: it must run again after a route with its own `<title>`.
	$effect(() => {
		// The start-up reads the published languages and texts: name the screen again after it.
		void started;
		const title = documentTitle({
			pathname: page.url.pathname,
			routeId: page.route.id,
			role: sessionStore.role,
			error: page.error,
			leaving
		});
		if (title !== null) document.title = title;
	});
</script>

<!-- A file dropped outside a drop target must not replace the page. -->
<svelte:window ondragover={refuseStrayFileDrop} ondrop={refuseStrayFileDrop} />

{#if startupIndependent}
	{@render children()}
{:else}
	{#await bantoReady}
		<StartupSplash />
	{:then}
		{#if startupDeferred}
			<StartupSplash />
		{:else}
			<!-- A tab that tries a language out says so on every screen (ADR-0044
			     "試し表示"). The shell shows the band under its own header; the
			     screens without a shell (login, a popped-out panel) get it here.
			     So does the error page: `+error.svelte` is this layout's own - the
			     only one - so it replaces the shell also when a load under `(app)`
			     fails (the guard's 503), while `page.route.id` still names `(app)`. -->
			{#if !page.route.id?.startsWith('/(app)') || page.error !== null}
				<MessageTrialBand />
			{/if}
			{@render children()}
			<ToastHost />
			<ConfirmHost />
		{/if}
	{/await}
{/if}
{#if leaving}
	<MessageTrialLeaving />
{/if}
