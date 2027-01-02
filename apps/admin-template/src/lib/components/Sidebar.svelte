<script lang="ts">
	/**
	 * App shell sidebar (visual-refresh-design.md §8.3). Sections: top row
	 * (brand) / primary nav / admin nav (role-gated, own heading) / fold
	 * button. The fold button is pinned to the bottom, above 900px only
	 * (aria-controls="app-sidebar"); only the menu between brand and button
	 * scrolls. Folded, the top row keeps the logo mark and the button keeps
	 * its icon, both on the icon column, so a second press unfolds. At
	 * <=900px the drawer is opened by Header.svelte's button.
	 * `overlayOpen` is owned by (app)/+layout.svelte (no
	 * new global store) and only matters at <=900px, where this component
	 * renders as a fixed slide-in drawer instead of the flex column.
	 */
	import { tick } from 'svelte';
	import { page } from '$app/state';
	import * as m from '#lib/paraglide/messages.js';
	import {
		isPathActive,
		navBarEntries,
		navLabel,
		navSections,
		resolveAppPath,
		type AppPath,
		type NavCount,
		type NavItem
	} from '#lib/navigation.js';
	import { loginBrand } from '#lib/banto/loginBrand.js';
	import { navIcon } from './navIcons';
	import { navBadges } from '#lib/navBadges.svelte.js';
	import { navCounts } from '#lib/navCounts.svelte.js';
	import { navBadgeText, navCountBadge } from './navCountBadge';
	import { settings } from '#lib/settings.svelte.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { Tooltip, narrowViewport } from '@banto/ui';
	import { PanelLeftClose, PanelLeftOpen } from '@lucide/svelte';

	interface Props {
		/** <=900px overlay drawer state (design.md §8.1); not a fold state - see the media query below. */
		overlayOpen?: boolean;
		/**
		 * Shown as the drawer above 900px (the menu bar layout's fallback,
		 * nav-menubar-plan.md §4.9): like the <=900px drawer it has no fold -
		 * full width with labels whatever `sidebarCollapsed` says, no fold button.
		 */
		drawer?: boolean;
		/**
		 * A count's own link was pressed (#1366). It may lead to the page already
		 * open (`?view=...` on the same path), which the shell's "close the drawer
		 * when the path changes" never sees: the shell closes the drawer here,
		 * and has `text` (the entry and its count) read out.
		 */
		onCountLink?: (event: MouseEvent & { currentTarget: HTMLAnchorElement }, text: string) => void;
	}

	let { overlayOpen = false, drawer = false, onCountLink }: Props = $props();

	const folded = $derived(settings.sidebarCollapsed && !drawer);
	// Folded for real (the <=900px drawer ignores the fold): a count is a dot
	// there, too small to press, so it is not a link of its own.
	const dotOnly = $derived(folded && !narrowViewport.current);
	const showFold = $derived(!narrowViewport.current && !drawer);

	// A drawer that is closed (<=900px, or the menu bar layout's stand-in) only
	// slides off screen: its links must leave the tab order and the a11y tree.
	// Focus inside it when it closes (Escape, a resize, a link) moves to the
	// header's drawer button instead of falling to <body>.
	const drawerClosed = $derived((drawer || narrowViewport.current) && !overlayOpen);
	let asideEl: HTMLElement | undefined = $state();
	let wasClosed: boolean | undefined;
	$effect.pre(() => {
		const closed = drawerClosed;
		const previous = wasClosed;
		wasClosed = closed;
		if (previous === undefined || previous || !closed) return;
		if (asideEl?.contains(document.activeElement) !== true) return;
		void tick().then(() => {
			const active = document.activeElement;
			if (active !== null && active !== document.body && !asideEl?.contains(active)) return;
			document.querySelector<HTMLElement>('header .drawer-button button')?.focus();
		});
	});

	function isActive(path: AppPath): boolean {
		return isPathActive(path, page.url.pathname);
	}

	// RBAC hiding + viewer-public allowlist: see navSections() in #lib/navigation.ts.
	const sections = $derived(
		navSections({ publicViewer: sessionStore.publicViewer, role: sessionStore.role })
	);
	// Grouped entries (NavItem.group) become headed groups; with no group this is the flat list.
	const mainEntries = $derived(navBarEntries(sections.main));
	const adminItems = $derived(sections.admin);

	const foldLabel = $derived(
		settings.sidebarCollapsed ? m['shell.expandSidebar']() : m['shell.collapseSidebar']()
	);
	const FoldIcon = $derived(settings.sidebarCollapsed ? PanelLeftOpen : PanelLeftClose);

	/** Unseen-change badge text (wired by (app)/+layout.svelte). Capped for layout stability. */
	const badgeText = navBadgeText;
</script>

<!-- An entry that declares a count (`NavItem.count`, #1366). Always inside
     `.nav-row`, count or not, so the entry's own link is never recreated when
     a count arrives. With a count the row has two links, siblings (a link
     cannot hold a link): the entry, then - laid over the row's end - the
     count, which leads to `count.href()`. Not pressable (no `href`, or the
     folded sidebar's dot): the count is part of the entry's link and of its
     name instead. -->
{#snippet countedLink(item: NavItem, count: NavCount)}
	{const Icon = $derived(navIcon(item.icon))}
	{const badge = $derived(navCountBadge(count, navCounts.count(item.path), dotOnly))}
	{const nameWithCount = $derived(
		badge && m['shell.navItemWithCount']({ label: navLabel(item), detail: badge.label })
	)}
	{const name = $derived(badge?.href ? undefined : nameWithCount)}
	<div class="nav-row">
		<a
			href={resolveAppPath(item.path)}
			class="nav-item"
			class:active={isActive(item.path)}
			aria-current={isActive(item.path) ? 'page' : undefined}
			aria-label={name}
			title={folded ? (name ?? navLabel(item)) : undefined}
		>
			<span class="icon"><Icon size={20} aria-hidden="true" /></span>
			<span class="label">{navLabel(item)}</span>
			{#if badge}
				<!-- With a link of its own this only keeps the badge's room in the row. -->
				<span
					class="nav-badge"
					class:nav-badge-room={badge.href !== undefined}
					aria-hidden="true"
					title={badge.href === undefined && !folded ? badge.label : undefined}
				>
					{badge.text}
				</span>
			{/if}
		</a>
		{#if badge?.href && nameWithCount}
			<Tooltip text={badge.label} describe={false}>
				{#snippet children(trigger)}
					<a
						{...trigger}
						href={badge.href}
						class="nav-count"
						aria-label={badge.label}
						onclick={(event) => onCountLink?.(event, nameWithCount)}
					>
						<span class="nav-badge" aria-hidden="true">{badge.text}</span>
					</a>
				{/snippet}
			</Tooltip>
		{/if}
	</div>
{/snippet}

{#snippet navLink(item: NavItem)}
	{#if item.count}
		{@render countedLink(item, item.count)}
	{:else}
		{@render plainLink(item)}
	{/if}
{/snippet}

{#snippet plainLink(item: NavItem)}
	{const Icon = $derived(navIcon(item.icon))}
	{const badgeCount = $derived(navBadges.count(item.path))}
	<a
		href={resolveAppPath(item.path)}
		class="nav-item"
		class:active={isActive(item.path)}
		aria-current={isActive(item.path) ? 'page' : undefined}
		title={folded ? navLabel(item) : undefined}
	>
		<span class="icon"><Icon size={20} aria-hidden="true" /></span>
		<span class="label">{navLabel(item)}</span>
		{#if badgeCount > 0}
			<span class="nav-badge" aria-label={m['shell.navUpdates']({ count: badgeCount })}>
				{badgeText(badgeCount)}
			</span>
		{/if}
	</a>
{/snippet}

<aside
	id="app-sidebar"
	bind:this={asideEl}
	inert={drawerClosed}
	class:collapsed={folded}
	class:overlay-open={overlayOpen}
	class:compact={settings.kiosk}
	class:has-fold={showFold}
>
	<!-- The logo is decoration, not a link or a toggle. -->
	<div class="brand">
		<div class="brand-logo">
			<span class="brand-mark" aria-hidden="true">
				<svg viewBox="0 0 24 24" width="14" height="14">
					<rect x="10" y="3" width="4" height="2" rx="1" />
					<circle cx="12" cy="12" r="6" />
					<rect x="10" y="19" width="4" height="2" rx="1" />
				</svg>
			</span>
			<!-- The brand name comes from loginBrand.ts (the one place rename.mjs
			     rewrites), so a non-ASCII --title never lands in this .svelte. -->
			<span class="brand-name">{loginBrand.name}</span>
		</div>
	</div>

	<div class="nav-scroll">
		<nav class="nav-section" aria-label={m['shell.mainNav']()}>
			{#each mainEntries as entry (entry.kind === 'item' ? entry.item.path : entry.key)}
				{#if entry.kind === 'item'}
					{@render navLink(entry.item)}
				{:else}
					<!-- A nav group (nav-menubar-plan D8-b): the visible heading is decoration for sighted
					     users, the group's name is carried by role="group" (same as the admin heading). -->
					<div class="nav-group" role="group" aria-label={m[entry.key]()}>
						<p class="section-heading" aria-hidden="true">{m[entry.key]()}</p>
						{#each entry.items as item (item.path)}
							{@render navLink(item)}
						{/each}
					</div>
				{/if}
			{/each}
		</nav>

		{#if adminItems.length > 0}
			<div class="section-divider"></div>
			<nav class="nav-section" aria-label={m['shell.adminNav']()}>
				<p class="section-heading" aria-hidden="true">{m['shell.adminHeading']()}</p>
				{#each adminItems as item (item.path)}
					{@render navLink(item)}
				{/each}
			</nav>
		{/if}
	</div>

	{#if showFold}
		<div class="fold">
			<!-- One persistent element: folding only changes its props, so focus
			     stays on it. Not rendered at <=900px (the header's drawer button
			     is the control there). The visible word is part of the
			     accessible name (WCAG 2.5.3). -->
			<Tooltip text={foldLabel} describe={false}>
				{#snippet children(trigger)}
					<button
						{...trigger}
						type="button"
						class="nav-item fold-button"
						aria-label={foldLabel}
						aria-expanded={!settings.sidebarCollapsed}
						aria-controls="app-sidebar"
						onclick={() => settings.toggleSidebar()}
					>
						<span class="icon"><FoldIcon size={20} aria-hidden="true" /></span>
						<span class="label">{m['shell.collapseSidebarShort']()}</span>
					</button>
				{/snippet}
			</Tooltip>
		</div>
	{/if}
</aside>

<style>
	aside {
		/* Pinned to the viewport while the page body scrolls
		   (choiapp-feedback-2026-09 §2): sticky keeps the document itself as the one
		   scroll container (SvelteKit scroll handling, anchor links and
		   full-page screenshots all keep working), unlike an inner
		   overflow pane. Long nav lists scroll within the aside. */
		position: sticky;
		top: 0;
		height: 100vh;
		height: 100dvh;
		overflow-y: auto;
		width: var(--banto-shell-sidebar-width);
		flex-shrink: 0;
		display: flex;
		flex-direction: column;
		background: var(--banto-surface);
		border-right: var(--banto-border-width) solid var(--banto-border);
		transition: width var(--banto-duration-base) var(--banto-ease-out);
		/* Glass preset (spec M12): no-op under standard (--banto-backdrop: none). */
		-webkit-backdrop-filter: var(--banto-backdrop, none);
		backdrop-filter: var(--banto-backdrop, none);
	}

	aside.collapsed {
		width: var(--banto-shell-sidebar-width-collapsed);
	}

	/* With the fold button (>900px, not a drawer) only the menu scrolls, so
	   the brand and the button stay in view. The drawers keep scrolling as a
	   whole (the aside above). */
	aside.has-fold {
		overflow: hidden;
	}

	aside.has-fold .nav-scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
	}

	.fold {
		flex-shrink: 0;
		padding: var(--banto-space-2);
		border-top: var(--banto-border-width) solid var(--banto-border);
	}

	/* A button that looks like a menu row (.nav-item). */
	.fold-button {
		width: 100%;
		border: none;
		background: transparent;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}

	.fold-button:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}

	.brand {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		height: var(--banto-shell-header-height);
		padding: 0 var(--banto-space-4);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		font-weight: 700;
	}

	/* Centre the 26px mark on the menu's 20px icon column (section + item
	   inset, both space-2), folded or not. */
	aside.has-fold .brand {
		padding: 0 var(--banto-space-2) 0 calc(var(--banto-space-2) * 2 - 3px);
	}

	.brand-logo {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		min-width: 0;
		overflow: hidden;
	}

	/* Folded: the row keeps only the mark. visibility (not just opacity)
	   takes the wordmark out of the accessibility tree. */
	aside.collapsed .brand-name {
		opacity: 0;
		visibility: hidden;
	}

	/* Kiosk shell (display-preset-plan.md D1-b): keep the brand row aligned
	   with Header.svelte's compact height. */
	aside.compact .brand {
		height: var(--banto-shell-header-height-compact);
	}

	.brand-mark {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		flex-shrink: 0;
		width: 26px;
		height: 26px;
		border-radius: var(--banto-radius-md);
		background: var(--banto-accent-gradient);
	}

	.brand-mark svg {
		fill: var(--banto-text-inverse);
	}

	.brand-name {
		overflow: hidden;
		white-space: nowrap;
		opacity: 1;
		transition:
			opacity var(--banto-duration-base) var(--banto-ease-out),
			visibility var(--banto-duration-base) var(--banto-ease-out);
	}

	.nav-section {
		display: flex;
		flex-direction: column;
		padding: var(--banto-space-2);
		gap: 2px;
	}

	/* A group box keeps the same row rhythm as the section: links stack with the nav's own gap. */
	.nav-group {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.section-divider {
		height: 1px;
		margin: var(--banto-space-1) var(--banto-space-4);
		background: var(--banto-border);
	}

	.section-heading {
		margin: var(--banto-space-2) var(--banto-space-2) var(--banto-space-1);
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-xs);
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		overflow: hidden;
		white-space: nowrap;
		opacity: 1;
		transition: opacity var(--banto-duration-base) var(--banto-ease-out);
	}

	aside.collapsed .section-heading {
		opacity: 0;
	}

	.nav-item {
		position: relative;
		display: grid;
		/* Fixed icon column (design.md §8.3): the icon's X coordinate never
		   moves on collapse - only the label track shrinks with the aside's
		   own width transition above. The third (auto) track holds the
		   unseen-change badge and collapses to 0 when absent. */
		grid-template-columns: 20px minmax(0, 1fr) auto;
		align-items: center;
		column-gap: var(--banto-space-2);
		padding: var(--banto-space-2) var(--banto-space-2);
		border-radius: var(--banto-radius-md);
		color: var(--banto-text-muted);
		text-decoration: none;
		transition:
			background var(--banto-duration-fast) var(--banto-ease-out),
			color var(--banto-duration-fast) var(--banto-ease-out);
	}

	.nav-item:hover {
		background: var(--banto-surface-hover);
		color: var(--banto-text);
	}

	.nav-item.active {
		background: color-mix(in srgb, var(--banto-primary) 14%, transparent);
		/* axe-core wcag2aa color-contrast (visual-refresh-plan.md §7.1): plain
		   --banto-primary on this tint background measures ~4.24:1, just under
		   the 4.5:1 text minimum - --banto-primary-hover (already defined,
		   previously unused) is darker/lighter enough per theme to clear it. */
		color: var(--banto-primary-hover);
		font-weight: 600;
	}

	.nav-item.active::before {
		content: '';
		position: absolute;
		inset-block: 4px;
		left: 0;
		width: 2px;
		border-radius: 2px;
		background: var(--banto-primary);
	}

	/* Glass preset accent (spec M12): the active nav item gets the accent
	   gradient. Scoped by the preset attribute so standard keeps the flat
	   tint above untouched. */
	:global([data-banto-preset='glass']) .nav-item.active {
		background: var(--banto-accent-gradient);
		color: var(--banto-text-inverse);
	}

	.icon {
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.label {
		overflow: hidden;
		white-space: nowrap;
		opacity: 1;
		transition: opacity var(--banto-duration-base) var(--banto-ease-out);
	}

	aside.collapsed .label {
		opacity: 0;
	}

	.nav-badge {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: 999px;
		background: var(--banto-primary-solid);
		color: var(--banto-on-solid);
		font-size: var(--banto-font-size-xs);
		font-weight: 700;
		line-height: 1;
	}

	/* A count with a link of its own (#1366). The entry's link keeps the whole
	   row - its background, hover and focus ring are what they are without a
	   count - and holds an invisible copy of the badge, so the label ends where
	   it would. The count's link lies over that end of the row: the full row
	   height, at least 32px wide, the visible pill where the copy is. */
	.nav-row {
		position: relative;
	}

	.nav-badge-room {
		visibility: hidden;
	}

	.nav-count {
		position: absolute;
		inset-block: 0;
		right: 0;
		display: flex;
		align-items: center;
		justify-content: flex-end;
		min-width: 32px;
		padding: 0 var(--banto-space-2);
		border-radius: var(--banto-radius-md);
		text-decoration: none;
	}

	.nav-count:hover .nav-badge {
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--banto-primary-solid) 35%, transparent);
	}

	.nav-count:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}

	/* Collapsed fold (>900px): the label track is gone, so the count pill
	   degrades to an unread dot pinned to the icon's corner. The count text
	   stays in the DOM for the aria-label; it is hidden visually via a zero
	   font-size (an sr-only clip would collapse the dot box itself). */
	aside.collapsed .nav-badge {
		position: absolute;
		top: 4px;
		left: 24px;
		min-width: 8px;
		width: 8px;
		height: 8px;
		padding: 0;
		font-size: 0;
	}

	@media (max-width: 900px) {
		aside {
			position: fixed;
			inset: 0 auto 0 0;
			z-index: var(--banto-z-sidebar);
			/* Overlay mode has no fold concept (design.md §8.3): always full
			   width regardless of the persisted collapsed setting. */
			width: var(--banto-shell-sidebar-width);
			box-shadow: var(--banto-shadow-lg);
			transform: translateX(-100%);
			transition: transform var(--banto-duration-base) var(--banto-ease-spring);
		}

		aside.collapsed {
			width: var(--banto-shell-sidebar-width);
		}

		aside.collapsed .label,
		aside.collapsed .brand-name,
		aside.collapsed .section-heading {
			opacity: 1;
			visibility: visible;
		}

		/* Overlay mode always shows labels, so the badge stays a count pill
		   (undo the collapsed-fold dot above). */
		aside.collapsed .nav-badge {
			position: static;
			min-width: 18px;
			width: auto;
			height: 18px;
			padding: 0 5px;
			font-size: var(--banto-font-size-xs);
		}

		aside.overlay-open {
			transform: translateX(0);
		}
	}
</style>
