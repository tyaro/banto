<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll, onNavigate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { getSessionController, notify, onInvalidate } from '@banto/admin-core';
	import { hasUnsavedChanges } from '@banto/forms';
	import { closeMessage } from '#lib/unsavedChanges.js';
	import * as m from '#lib/paraglide/messages.js';
	import { guardWindowClose } from '#lib/banto/windowCloseGuard.js';
	import { isLeavingForLogin, leaveForLogin } from '#lib/banto/logout.svelte.js';
	import { OWNER_CHANGE_POLICY, watchOwnerChanges } from '#lib/banto/ownerChange.js';
	import { isNavigationSettled } from '#lib/banto/navigationSettled.svelte.js';
	import Header from '#lib/components/Header.svelte';
	import ConnectionBanner from '#lib/components/ConnectionBanner.svelte';
	import MessageTrialBand from '#lib/components/MessageTrialBand.svelte';
	import CountLinkAnnouncer from '#lib/components/CountLinkAnnouncer.svelte';
	import Sidebar from '#lib/components/Sidebar.svelte';
	import ShellLauncher from '#lib/components/ShellLauncher.svelte';
	import { settings } from '#lib/settings.svelte.js';
	import { createShellDrawer, narrowViewport, resolveShellNav } from '@banto/ui';
	import { providePageViewMenuHost } from '#lib/pageViewMenu.svelte.js';
	import CommandPalette from '#lib/components/CommandPalette.svelte';
	import { commandPaletteStore } from '#lib/commandPalette.svelte.js';
	import { appShortcuts, commandPaletteCommand } from '#lib/shortcuts.js';
	import { watchRecentCommandOwner } from '#lib/recentCommands.js';
	import { navBadgeItems, navCountEntries, navItems, navSections } from '#lib/navigation.js';
	import { navBadges } from '#lib/navBadges.svelte.js';
	import { navCounts } from '#lib/navCounts.svelte.js';
	import { isTauri } from '#lib/banto/setup.js';
	import { getServerStatus } from '#lib/banto/serverAdmin.js';
	import { notifyServerPortNoticeOnce } from '#lib/banto/serverPortNotice.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isAdmin } from '#lib/permissions.js';

	let { children, data } = $props();

	// Issue #215/#255 (4th review): a page belongs to the session it was
	// built for. When the session ends or its owner changes while a page is
	// open (a revocation followed by the automatic move to the public viewer,
	// another identity confirmed on a guard re-run), SvelteKit re-runs the
	// loads but keeps the SAME page component - its in-memory state (a
	// list's search terms and sort, the highlighted row, a detail form's
	// unsaved input) would survive into the next session and could even be
	// saved back on its behalf. So the page is shown only while the session
	// generation its loads confirmed (`data.sessionGeneration`, from
	// `+layout.ts`) is still the live one, and is rebuilt from scratch
	// (`{#key}`) once the next session's loads complete. Between the end of
	// one session and those loads (a moment, until the guard redirects or
	// confirms the next identity) nothing of the old page is on screen. A
	// guard re-run that confirms the same session keeps the generation, so an
	// ordinary `refreshAll()` never rebuilds the page.
	//
	// Issue #290: the key also carries the route params. SvelteKit reuses the
	// page component for a move between two URLs of the SAME route (items/1 ->
	// items/2: only its `params` update), so a page that reads its id once at
	// setup (the items detail page) would keep the previous record's form,
	// attachments and save target under the new URL. A new param value is a
	// new page. The params of different routes never coincide, and a move to
	// another route already rebuilds the page, so this only adds the
	// same-route/other-id case.

	// Issue #214: while any page's unsaved-changes guard is pending, also
	// ask before the desktop window closes. Watched only while something is
	// unsaved - see windowCloseGuard.ts's doc comment for why (no-op outside
	// Tauri). `$derived` so the effect re-runs only when the boolean flips,
	// not on every keystroke that re-evaluates a form's `isDirty`.
	const unsaved = $derived(hasUnsavedChanges());
	$effect(() => {
		if (!unsaved) return;
		return guardWindowClose(hasUnsavedChanges, closeMessage);
	});

	// Issue #260 (design §6.1 wiring ①, since 実装-2): whenever the session
	// controller's generation differs from the one this page's load confirmed,
	// re-run the loads (`refreshAll()`), which confirm the session again
	// and send the screen to /login, a publicViewer grant session, the retryable
	// error page, or the rebuilt page of the (new) user. This covers every
	// way the generation moves - a background revocation confirmed `none`
	// (Issue #241, formerly `onSessionEnded`), an ending confirmed before this
	// layout mounted (S-34/S-74: checked on mount), and another tab's login
	// that goes unknown -> active without ever passing `none` (S-79, and the
	// same user again, S-80). `requestedFor` keeps one invalidation per
	// generation (a load that confirms the same generation again, or a slow
	// one, does not stack them). The login target is a forced navigation for
	// the unsaved-changes guard (`#lib/unsavedChanges.ts`).
	// While this tab is logging out (or leaving for /login under the
	// 'relogin' policy below), no re-load: that sequence goes to /login
	// itself, and an invalidation started here would win over the navigation
	// (`#lib/banto/logout.svelte.ts`). `isLeavingForLogin()` is reactive, so a
	// generation change skipped meanwhile is handled once it ends if the
	// layout is still mounted (another session was confirmed instead, or the
	// logout could not be confirmed).
	// Issue #326: nor while a navigation is in flight (another tab's login or
	// a background revocation can land in the middle of one, and this layout
	// is mounted at the end of one). A `refreshAll()` started then makes
	// SvelteKit abort the navigation - the user's move is lost - and skip
	// `beforeNavigate`, the unsaved-changes guard, afterwards
	// (`#lib/banto/navigationSettled.svelte.ts`). `isNavigationSettled()` is
	// reactive too: once the navigation completes, this compares the
	// generation ITS load confirmed and re-runs only if that one is stale.
	const sessionController = getSessionController();
	let requestedFor = -1;
	$effect(() => {
		const generation = sessionController.snapshot.generation;
		if (isLeavingForLogin()) return;
		if (!isNavigationSettled()) return;
		if (generation !== data.sessionGeneration && requestedFor !== generation) {
			requestedFor = generation;
			void refreshAll();
		}
	});

	// Issue #260 (実装-3, design §6.1 wiring ②, #257): another tab logged in
	// as a different user. The controller keeps the change until it is
	// handled (`snapshot.pendingOwnerChange`), so a change confirmed while
	// this layout was not mounted (the 503 page in between, S-81) is
	// reported on mount; a confirmed `none` discards it (S-83). Wiring ①
	// already rebuilds the screen for the new user; this only tells them (or,
	// with `'relogin'`, sends them to /login). The shared token is never
	// cleared here (I-17). Wiring ③ - a confirmation that fails after the
	// switch - is the load's 503 (`+layout.ts`): not left automatically
	// (S-36/S-60).
	// `untrack`: runs once per mount (the subscription does the rest), not
	// again on every snapshot this reads.
	$effect(() =>
		untrack(() =>
			watchOwnerChanges(sessionController, {
				policy: OWNER_CHANGE_POLICY,
				notify: (policy) =>
					notify(
						'info',
						policy === 'relogin' ? m['session.ownerChangedRelogin']() : m['session.ownerChanged']()
					),
				goToLogin: () => leaveForLogin(() => goto(resolve(`login`)))
			})
		)
	);

	// Launch-time LAN port fallback (the saved port was in use, so the
	// embedded server started on the next free port, or not at all): tell an
	// admin once per page load (`#lib/banto/serverPortNotice.ts`). Desktop
	// window only - the LAN surface has no embedded-server controls.
	$effect(() => {
		if (!isTauri() || !isAdmin(sessionStore.role)) return;
		untrack(() => void notifyServerPortNoticeOnce({ getStatus: getServerStatus, notify }));
	});

	// Command palette history is per user (#258): dropped on a confirmed
	// `none`, and another owner's entry dropped once an owner is confirmed
	// (the same hygiene the controller does for the list view state). The
	// owner check on read is the safety boundary; this only avoids lingering.
	$effect(() => untrack(() => watchRecentCommandOwner(sessionController)));

	// Nav badge wiring (see #lib/navBadges.svelte.ts's doc comment for the
	// ownership split). Subscribed once for the app shell's lifetime; the
	// handler reads `page.url.pathname` non-reactively at event time - an
	// invalidation for the resource of the page currently on screen is not
	// an "unseen" change (the page's own list resource refetches it live),
	// so it never increments. A reconnect 'resync' (#289) is no known change
	// either and never increments. An entry with a count (#1366) has that one
	// badge only (nav-count-design N8): its unseen changes are not counted, so
	// no layout of the nav shows them.
	$effect(() => {
		const unsubscribes = navBadgeItems(navItems).map((item) =>
			onInvalidate(item.badgeResource, (_resource, reason) =>
				navBadges.noteInvalidation(item.path, page.url.pathname, reason)
			)
		);
		return () => unsubscribes.forEach((unsubscribe) => unsubscribe());
	});

	// Landing on a page marks its nav entry's changes as seen. `untrack`
	// keeps `pathname` as this effect's only dependency (conventions §8):
	// `clearFor` both reads and writes the store's count map, which would
	// otherwise re-trigger this effect on every badge increment.
	$effect(() => {
		const pathname = page.url.pathname;
		untrack(() => navBadges.clearFor(pathname));
	});

	// View Transitions on page navigation (design.md §11.1). The
	// startViewTransition existence check is the only branch - unsupporting
	// browsers (older LAN clients) fall through to SvelteKit's normal instant
	// swap. Also skipped under prefers-reduced-motion, on top of the token
	// mechanism in banto.css that already zeroes --banto-duration-* there
	// (belt and suspenders: this skips starting a transition at all, rather
	// than starting one that resolves to a 0ms crossfade).
	onNavigate((navigation) => {
		if (navigation.shallow) return;
		if (!document.startViewTransition) return;
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
		return new Promise((resolve) => {
			document.startViewTransition(async () => {
				resolve();
				await navigation.complete;
			});
		});
	});

	// <=900px sidebar overlay (visual-refresh-design.md §8.1). Local state
	// here (not a new global store, per the design doc) - passed down to
	// Sidebar/Header as props. Distinct from `settings.sidebarCollapsed`
	// (the >900px fold), which is a persisted, unrelated setting. The state
	// (@banto/ui, #850) closes itself when the drawer is gone: the dock
	// layout (no hamburger), the menu bar back (wider than 900px, or the
	// room came back), a resize.
	const launcher = $derived(settings.navLayout === 'launcher');
	const menubar = $derived(settings.navLayout === 'menubar');
	// Menu bar layout (nav-menubar-plan.md §4.9, D10-a): above 900px the
	// header carries the nav and there is no sidebar; at <=900px the sidebar
	// is the drawer, as in the sidebar layout. Above 900px the drawer also
	// stands in while the header's main nav is too narrow even for "more"
	// (200% text, long translations): `menubarInsufficient`, reported by
	// HeaderNav through Header.svelte. The header leaves the bar at <=900px
	// (and on a layout switch), so the flag is dropped there - a fresh bar
	// measures from scratch and reports again.
	let menubarInsufficient = $state(false);
	$effect(() => {
		if (!menubar || narrowViewport.current) menubarInsufficient = false;
	});
	const shellNav = $derived(
		resolveShellNav(settings.navLayout, narrowViewport.current, menubarInsufficient)
	);
	// Above 900px Sidebar.svelte is a column, not a drawer: this is the menu
	// bar layout's fallback while the bar does not fit.
	const menubarWideDrawer = $derived(shellNav.drawerMode && !narrowViewport.current);
	const drawer = createShellDrawer({ isDrawer: () => shellNav.drawerMode });
	const overlayOpen = $derived(drawer.open);

	function closeOverlay(): void {
		drawer.close();
	}

	// The link may lead to the page already open: say what it opened (#1366).
	let countLinkAnnouncer: ReturnType<typeof CountLinkAnnouncer> | undefined;
	function onCountLink(
		event: MouseEvent & { currentTarget: HTMLAnchorElement },
		text: string
	): void {
		closeOverlay();
		countLinkAnnouncer?.pressed(event, text);
	}

	function toggleOverlay(): void {
		drawer.toggle();
	}

	// Close on navigation success (design.md §8.1). `page.url.pathname` is
	// reactive via $app/state; this effect fires whenever it changes,
	// including the no-op case where the overlay is already closed.
	$effect(() => {
		// Bare read registers `pathname` as this effect's dependency.
		// eslint-disable-next-line @typescript-eslint/no-unused-expressions
		page.url.pathname;
		closeOverlay();
	});

	// Navigation counts (#1366, `#lib/navCounts.svelte.ts`): the store asks for
	// the counts of the entries THIS session sees (`navSections`, the same list
	// the nav shows - an admin-only entry sends nothing for anyone else). The
	// sidebar, the dock and the menu bar all show them, and one of the three is
	// always on screen here, so the layout does not matter: switching it reads
	// nothing again. A sidebar that is a closed drawer counts as on screen, on
	// purpose: its counts are there the moment it opens (each read also extends
	// the session's idle window). A new list keeps the entries that stay (they
	// are not read again) and ends the ones that left.
	const countEntries = $derived(
		navCountEntries(
			navSections({ publicViewer: sessionStore.publicViewer, role: sessionStore.role })
		)
	);
	$effect(() => {
		// Also after a change of session that leaves the list as it was (another
		// user of the same role): the store reads nothing until it is handed the
		// new session's list. Handing over the same list again reads nothing.
		void sessionController.snapshot;
		navCounts.start(countEntries);
	});
	$effect(() => () => navCounts.stop());

	const launcherPosition = $derived(settings.launcherPosition);

	// #663 ①-C: a page's View menu goes into the bar exactly while the bar is
	// on screen (no sidebar/drawer); otherwise the page shows its own button.
	providePageViewMenuHost(() => shellNav.showBar && !shellNav.showSidebar);

	// The toast stack is a sibling of this shell (routes/+layout.svelte), so a
	// variable set here would not reach it: while the dock is shown, root
	// attributes (the layout and the bar's edge, D4) let banto.css move
	// `--banto-toast-bottom` / `--banto-toast-right` clear of the bar (§4.1).
	// Removed on teardown - screens without the dock (login) keep the toasts
	// where they were.
	$effect(() => {
		if (!launcher) return;
		const root = document.documentElement;
		root.setAttribute('data-banto-shell-nav', 'launcher');
		root.setAttribute('data-banto-shell-launcher-position', launcherPosition);
		return () => {
			root.removeAttribute('data-banto-shell-nav');
			root.removeAttribute('data-banto-shell-launcher-position');
		};
	});

	// Ctrl+K / Cmd+K (spec M16): a global toggle registered here (the app
	// shell), not inside CommandPalette itself - it must keep working to
	// CLOSE the palette while focus is inside its own search input (or any
	// other input/textarea on the page), which a listener scoped to just the
	// palette component couldn't do once it's unmounted. Since #435 PR-11 it
	// is a command of the app's shortcut dispatcher (#lib/shortcuts.ts): the
	// open palette's dialog is its `ownerLayer`, so another Modal / Drawer or
	// a menu keeps it from opening, and an IME composition never toggles it.
	let paletteHost = $state<HTMLElement | null>(null);
	$effect(() =>
		untrack(() =>
			appShortcuts.register('shell', [
				commandPaletteCommand({
					title: m['shell.openCommandPalette'](),
					toggle: () => commandPaletteStore.toggle(),
					layer: () => paletteHost?.querySelector('[role="dialog"][aria-modal="true"]') ?? null,
					isRepeat: appShortcuts.isRepeat
				})
			])
		)
	);

	// Page commands (the dashboard's Ctrl+S) come through the same dispatcher.
	// Escape also closes the sidebar overlay here (design.md §8.1), unless
	// the command palette is open - that owns Escape itself while visible.
	function handleKeydown(event: KeyboardEvent): void {
		if (appShortcuts.handle(event)) return;
		if (event.key === 'Escape' && overlayOpen && !commandPaletteStore.open) {
			closeOverlay();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

<div
	class={[
		'shell',
		{
			'with-launcher': launcher,
			'launcher-top': launcher && launcherPosition === 'top',
			'launcher-left': launcher && launcherPosition === 'left',
			'launcher-right': launcher && launcherPosition === 'right',
			kiosk: settings.kiosk
		}
	]}
>
	{#if launcher}
		<ShellLauncher />
	{:else if shellNav.showSidebar}
		{#if menubarWideDrawer}
			<!-- Above 900px Sidebar.svelte is a column, not a drawer: this
			     wrapper slides it in like its <=900px drawer (§4.9). Hidden
			     while closed so its links leave the tab order and the a11y tree. -->
			<div class={['menubar-drawer', { open: overlayOpen }]}>
				<Sidebar {overlayOpen} drawer {onCountLink} />
			</div>
		{:else}
			<Sidebar {overlayOpen} {onCountLink} />
		{/if}
		{#if overlayOpen}
			<button
				type="button"
				class={['overlay-backdrop', { wide: menubarWideDrawer }]}
				aria-label={m['shell.closeSidebar']()}
				onclick={closeOverlay}
			></button>
		{/if}
	{/if}
	<div class="main">
		<Header
			{overlayOpen}
			onToggleOverlay={toggleOverlay}
			{menubarInsufficient}
			onMenubarInsufficient={(insufficient) => (menubarInsufficient = insufficient)}
		/>
		<ConnectionBanner />
		<MessageTrialBand />
		<main>
			{#if data.sessionGeneration === sessionController.snapshot.generation}
				{#key `${data.sessionGeneration}:${JSON.stringify(page.params)}`}
					{@render children()}
				{/key}
			{/if}
		</main>
	</div>
</div>

<CountLinkAnnouncer bind:this={countLinkAnnouncer} />

{#if commandPaletteStore.open}
	<!-- The host only lets the Ctrl+K command find the palette's dialog (its
	     `ownerLayer`); `display: contents` keeps it out of the layout. -->
	<div class="palette-host" bind:this={paletteHost}>
		<CommandPalette />
	</div>
{/if}

<style>
	.shell {
		display: flex;
		min-height: 100vh;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	main {
		flex: 1;
		padding: var(--banto-space-5);
	}

	/* Dock layout (nav-launcher-plan.md §4.1): the fixed bar must not cover
	   the end of the page. */
	.shell.with-launcher main {
		padding-bottom: calc(var(--banto-space-5) + var(--banto-shell-launcher-reserve));
	}

	/* A top / left / right bar (D4) takes the room on that side instead. */
	.shell.launcher-top main,
	.shell.launcher-left main,
	.shell.launcher-right main {
		padding-bottom: var(--banto-space-5);
	}

	/* The top bar sits below the header (the header stays the top row): the
	   bar is pushed down by the header's height - the compact one in the
	   kiosk shell (Header.svelte's `compact`) - and the page starts below
	   the bar. */
	.shell.launcher-top {
		--banto-shell-launcher-inset-top: calc(
			var(--banto-shell-header-height) + var(--banto-trial-band-height, 0px)
		);
	}

	.shell.launcher-top.kiosk {
		--banto-shell-launcher-inset-top: calc(
			var(--banto-shell-header-height-compact) + var(--banto-trial-band-height, 0px)
		);
	}

	/* The band of a tab that tries a language out (MessageTrialBand.svelte)
	   sticks right below the header; its height (0 without a trial) pushes the
	   top bar down above. */
	.shell {
		--banto-trial-band-top: var(--banto-shell-header-height);
	}

	.shell.kiosk {
		--banto-trial-band-top: var(--banto-shell-header-height-compact);
	}

	.shell.launcher-top main {
		padding-top: calc(var(--banto-space-5) + var(--banto-shell-launcher-reserve));
	}

	.shell.launcher-left main {
		padding-left: calc(var(--banto-space-5) + var(--banto-shell-launcher-reserve));
	}

	.shell.launcher-right main {
		padding-right: calc(var(--banto-space-5) + var(--banto-shell-launcher-reserve));
	}

	/* The vertical room <main> leaves around its content: the header plus main's
	   top and bottom padding plus the dock's / tab bar's vertical reserve. A page
	   that sizes itself to the viewport (/tree/workspace) subtracts only this.
	   Private to the template shell, not a theme token. Change it together with
	   the main padding rules above and in the 900px media below. */
	.shell {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height) + var(--banto-space-5) * 2
		);
	}

	.shell.kiosk {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height-compact) + var(--banto-space-5) * 2
		);
	}

	.shell.with-launcher,
	.shell.launcher-top {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height) + var(--banto-space-5) * 2 +
				var(--banto-shell-launcher-reserve)
		);
	}

	.shell.with-launcher.kiosk,
	.shell.launcher-top.kiosk {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height-compact) + var(--banto-space-5) * 2 +
				var(--banto-shell-launcher-reserve)
		);
	}

	.shell.launcher-left,
	.shell.launcher-right {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height) + var(--banto-space-5) * 2
		);
	}

	.shell.launcher-left.kiosk,
	.shell.launcher-right.kiosk {
		--banto-shell-main-block-inset: calc(
			var(--banto-shell-header-height-compact) + var(--banto-space-5) * 2
		);
	}

	.palette-host {
		display: contents;
	}

	.overlay-backdrop {
		display: none;
		position: fixed;
		inset: 0;
		z-index: var(--banto-z-sidebar-scrim);
		margin: 0;
		padding: 0;
		border: none;
		cursor: default;
		/* Theme scrim token (#220 phase 2a): the same dimming film as the
		   CommandPalette overlay, intentionally black in every theme. */
		background: var(--banto-scrim);
	}

	/* Menu bar layout, too narrow above 900px (nav-menubar-plan.md §4.9): the
	   same drawer as Sidebar.svelte's <=900px one, around the sidebar column. */
	.overlay-backdrop.wide {
		display: block;
	}

	.menubar-drawer {
		position: fixed;
		inset: 0 auto 0 0;
		z-index: var(--banto-z-sidebar);
		box-shadow: var(--banto-shadow-lg);
		transform: translateX(-100%);
		visibility: hidden;
		transition:
			transform var(--banto-duration-base) var(--banto-ease-spring),
			visibility 0s linear var(--banto-duration-base);
	}

	.menubar-drawer.open {
		transform: translateX(0);
		visibility: visible;
		transition: transform var(--banto-duration-base) var(--banto-ease-spring);
	}

	@media (max-width: 900px) {
		/* The full-width tab bar instead, whatever the position (§4.6, D5). */
		.shell.with-launcher main,
		.shell.launcher-top main,
		.shell.launcher-left main,
		.shell.launcher-right main {
			padding: var(--banto-space-5) var(--banto-space-5)
				calc(var(--banto-space-5) + var(--banto-shell-launcher-tabbar-reserve));
		}

		.shell.with-launcher,
		.shell.launcher-top,
		.shell.launcher-left,
		.shell.launcher-right {
			--banto-shell-main-block-inset: calc(
				var(--banto-shell-header-height) + var(--banto-space-5) * 2 +
					var(--banto-shell-launcher-tabbar-reserve)
			);
		}

		.shell.with-launcher.kiosk,
		.shell.launcher-top.kiosk,
		.shell.launcher-left.kiosk,
		.shell.launcher-right.kiosk {
			--banto-shell-main-block-inset: calc(
				var(--banto-shell-header-height-compact) + var(--banto-space-5) * 2 +
					var(--banto-shell-launcher-tabbar-reserve)
			);
		}

		.overlay-backdrop {
			display: block;
		}
	}
</style>
