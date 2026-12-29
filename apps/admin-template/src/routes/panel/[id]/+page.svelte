<script lang="ts">
	/**
	 * Standalone panel window (spec §5.3 v2 pop-out). Deliberately OUTSIDE the
	 * `(app)` route group: it gets none of that group's shell (no
	 * Sidebar/Header, `routes/(app)/+layout.svelte`) AND none of its auth
	 * GUARD (`routes/(app)/+layout.ts`'s `redirect(307, '/login')`) - a
	 * popped-out panel is a chrome-less native window whose ONLY content is
	 * this one panel, and it must never redirect: the main window (and ONLY
	 * the main window) owns the login flow, so an unauthenticated visit here
	 * just shows a message instead.
	 *
	 * Works in two contexts with identical code:
	 *  - as this route rendered in a plain browser tab (Playwright-verifiable
	 *    in this dev environment, which has no webkit2gtk to run the real
	 *    Tauri multiwindow path);
	 *  - as the actual content of the native `WebviewWindow` the
	 *    `banto-tauri-panel` plugin opens (its default route `panel/{id}`,
	 *    ADR-0037) - not verifiable here, verify on a machine with webkit2gtk.
	 */
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { getSessionController, resolveSettled } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { withUsualLanguage } from '#lib/banto/displayLanguage.js';
	import { bantoReady } from '#lib/banto/setup.js';
	import { notifyPanelReady } from '#lib/banto/popout.js';
	import { passwordChangeRequired } from '#lib/banto/passwordChange.js';
	import {
		createDashboardData,
		type DashboardDataSource
	} from '#lib/banto/dashboardData.svelte.js';
	import { findDashboardWidget } from '#lib/banto/dashboardWidgets.js';
	import PanelIcon from '#lib/components/PanelIcon.svelte';
	import DashboardWidgetFrame from '#lib/components/dashboard/DashboardWidgetFrame.svelte';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { readFailureView } from '#lib/resource/readState.svelte.js';
	import { createSessionData } from './sessionData.js';

	const id = $derived(page.params.id ?? '');
	const def = $derived(findDashboardWidget(id));

	// 'unverified' (Issue #204): the server could not check the session (a
	// 500 / unreachable). Not the same as logged out - say so, and keep the
	// stored token for the next attempt (reopening the panel retries).
	// Issue #260 (v2.0.0): confirmed through this window's SessionController
	// (`resolveSettled` never rejects) - the provider has no `check()` any
	// more.
	//
	// Issue #1128: after that first check the window FOLLOWS the controller's
	// snapshot instead of keeping the first answer. The session is the main
	// window's: its logout (or its closing) must take this window's session
	// away, and its login must bring it back. A Tauri window (IPC, the
	// process's one session) follows whenever its controller confirms the
	// session again; in a window without IPC (a shell on an HTTP origin that
	// wires `createPanelSessionAuthProvider` - the template does not, see
	// docs/recipes/panel-windows.md) the hand-over tells the controller right
	// away.
	const controller = getSessionController();
	let firstCheck: 'pending' | 'done' | 'unverified' = $state('pending');

	$effect(() => {
		void (async () => {
			await bantoReady; // provider selection (spec §11.1's three-way probe) must finish first
			const result = await resolveSettled(controller);
			firstCheck = result.outcome === 'unverified' ? 'unverified' : 'done';
		})();
	});

	// Issue #1351: an account that must change its password reads nothing here
	// either (the main window has the form).
	const authState: 'checking' | 'ok' | 'passwordChange' | 'unauthenticated' | 'unverified' =
		$derived.by(() => {
			if (firstCheck === 'pending') return 'checking';
			const snapshot = controller.snapshot;
			if (snapshot.status === 'active') {
				return passwordChangeRequired(snapshot.identity) ? 'passwordChange' : 'ok';
			}
			if (snapshot.status === 'none') return 'unauthenticated';
			// `unknown`: the check could not be made, or a change of the session is
			// being confirmed (the controller does that by itself).
			return firstCheck === 'unverified' || snapshot.verification.state === 'failed'
				? 'unverified'
				: 'checking';
		});

	// This window is its own document (its own JS heap, no cache shared with the main window), so
	// it reads its own copy of the data - only once the session is confirmed (again after the
	// session came back, #1128). The widget gets it as a prop, like on the dashboard page
	// (dashboardData.svelte.ts, #716 W1).
	//
	// The data belongs to the session it was read in (#1128, review of PR #1132). The session
	// that comes back may be another user's (the main window logged out and somebody else logged
	// in), and a data source keeps its rows while it reads again and after a failed read - so it
	// is not reused: one source per session GENERATION (`sessionData.ts`), like the generation key
	// of `routes/(app)/+layout.svelte`. A logout disposes it; a session that is only being
	// confirmed again (`unknown`) keeps it, and it is drawn again only for the same generation.
	const sessionData = createSessionData(createDashboardData, (source) => source.dispose());
	let read = $state.raw<{ generation: number; source: DashboardDataSource } | null>(null);
	// Read one by one: the effect below runs again when one of them changes, not at every commit
	// of the controller (a session confirmed again as the same one reads nothing again).
	const sessionStatus = $derived(controller.snapshot.status);
	const sessionGeneration = $derived(controller.snapshot.generation);
	$effect(() => {
		const generation = sessionGeneration;
		if (sessionStatus === 'none' || authState === 'passwordChange') {
			read = null;
			untrack(() => sessionData.drop());
		} else if (authState === 'ok') {
			// Untracked: what creating and loading the source reads is not this effect's business.
			const source = untrack(() => sessionData.of(generation));
			read = { generation, source };
			untrack(() => void source.load());
		}
	});
	$effect(() => () => sessionData.drop());
	// Only the data of the session that is active NOW is ever drawn: `null` until the effect above
	// has made this generation's (the template then says "loading").
	const data = $derived(
		authState === 'ok' && read !== null && read.generation === sessionGeneration
			? read.source
			: null
	);

	// #1326: see the dashboard page. A failed first read draws no widget (it would say 0).
	const failure = $derived(data ? readFailureView(data) : null);

	// #1224: focus the first panel heading once. A session recheck can
	// remount it later, when the user may already be working in the panel.
	let initialFocusHandled = false;
	let heading: HTMLHeadingElement | undefined = $state();
	$effect(() => {
		if (initialFocusHandled || authState === 'checking') return;
		if (authState === 'ok' && (!heading || !data || data.loading)) return;
		initialFocusHandled = true;
		if (document.activeElement === document.body) heading?.focus({ preventScroll: true });
		void notifyPanelReady().catch((error) =>
			console.error('Panel ready notification failed', error)
		);
	});

	// The route's own viewport is the widget's height budget (no dashboard chrome around it
	// here): `DashboardWidgetFrame` measures the body's content box, as in a pane of the dock.
</script>

<!-- The panel's name alone, the same text as the native window's title (#1024): the
     `banto-tauri-panel` plugin names the document with it before this page has loaded, so
     the title a screen reader reads does not change when the page takes over. -->
<svelte:head>
	<!-- The window's title and the browser's history outlive the page: never a text that is only
	     tried out on this tab (ADR-0044 "試し表示"). -->
	<title>{withUsualLanguage(() => def?.title) ?? id}</title>
</svelte:head>

{#if authState === 'checking'}
	<p class="status">{m['dashboard.panelChecking']()}</p>
{:else if authState === 'unauthenticated'}
	<p class="status">{m['dashboard.panelLoginRequired']()}</p>
{:else if authState === 'passwordChange'}
	<p class="status">{m['auth.changeRequiredPanel']()}</p>
{:else if authState === 'unverified'}
	<p class="status">{m['app.sessionCheckFailed.title']()}</p>
{:else}
	<div class="panel-window">
		<header class="panel-header">
			{#if def?.icon}<span class="icon" aria-hidden="true"><PanelIcon icon={def.icon} /></span>{/if}
			<h1 class="title" bind:this={heading} tabindex="-1">{def?.title ?? id}</h1>
		</header>
		<div class="panel-body">
			{#if failure === 'replace' && data?.error}
				<ResourceLoadFailure error={data.error} onReload={() => void data?.load()} />
			{:else if data === null || !data.loaded}
				<p class="panel-status">{m['common.loading']()}</p>
			{:else if def}
				{#if failure === 'banner' && data.error}
					<ResourceLoadError error={data.error} onReload={() => void data?.load()} />
				{/if}
				<div class="panel-widget">
					<DashboardWidgetFrame widget={def} {data} />
				</div>
			{:else}
				<p class="panel-status">{m['dashboard.unknownPanel']()}</p>
			{/if}
		</div>
	</div>
{/if}

<style>
	.status {
		min-height: 100vh;
		display: grid;
		place-items: center;
		margin: 0;
		padding: var(--banto-space-4);
		text-align: center;
		color: var(--banto-text-muted);
	}

	/* Caption-style status text (dashboard page's .card-caption, spec §10). */
	.panel-status {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		text-wrap: pretty;
	}

	.panel-window {
		height: 100vh;
		display: flex;
		flex-direction: column;
	}

	.panel-header {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		height: var(--banto-dock-titlebar-height, 2rem);
		padding: 0 var(--banto-space-3);
		background: var(--banto-surface-raised);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		font-size: var(--banto-font-size-md);
		font-weight: 600;
		color: var(--banto-text);
	}

	.panel-header h1 {
		margin: 0;
		font: inherit;
	}

	.panel-body {
		flex: 1;
		min-height: 0;
		overflow: auto;
		box-sizing: border-box;
		padding: var(--banto-space-3);
		background: var(--banto-surface);
		display: flex;
		flex-direction: column;
	}

	/* The widget takes what the failure banner (#1326) leaves. */
	.panel-widget {
		flex: 1;
		min-height: 0;
	}
</style>
