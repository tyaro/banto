<script lang="ts">
	/**
	 * The shared body of Modal.svelte and Drawer.svelte (package-internal, not
	 * exported; docs/adr/0018-shared-ui-package.md §10, phase 4). The two
	 * differ only in placement and motion (`variant`), so the logic lives
	 * once here - banto-hub kept two copies that had to be edited in lockstep.
	 *
	 * Contract (banto-hub T13-1 / T19 S1-b / TAG-UX-C / #381, unchanged):
	 *
	 * - Esc, the scrim click and × all go through one `requestClose()`:
	 *   `onRequestClose()` may veto, then `onclose()`. It is idempotent - an
	 *   outro keeps the panel clickable for a moment, and a second × must not ask
	 *   the unsaved-changes question twice. "Closed" means the parent set `open`
	 *   to false: a parent that keeps it open (no `onclose`, or a later decision)
	 *   leaves a fully working, still detectable layer.
	 * - `dirty` blocks only the accidental routes (Esc, scrim) and reports
	 *   `onBlockedClose()`; × is deliberate and always reaches `onRequestClose`
	 *   (`isCloseAllowed`).
	 * - The layer promises of `layering.ts`: Esc at window level, consumed when
	 *   it closes us, yielded to an already-consumed Esc or a layer above;
	 *   `data-layer-inactive` from the moment `open` is false (promise 6, set
	 *   synchronously when the parent closed inside `onclose` - the re-render is
	 *   too late for the next Esc); focus trap while open; focus back to the
	 *   opener on close.
	 * - Motion is CSS, driven by the theme's motion tokens like Menu / ToastHost /
	 *   CommandPalette (`--banto-duration-*`, `--banto-ease-out`; reduced motion
	 *   turns the tokens to 0ms): the entry uses `@starting-style`, the exit keeps
	 *   the layer mounted (`leaving`) for `--banto-duration-base`, `inert` so
	 *   neither Tab nor clicks can reach the fading layer (`data-layer-inactive`
	 *   alone only hides it from the layer checks).
	 * - On open, focus goes to the first focusable (the × in the header comes
	 *   first in DOM order), or to `initialFocus` when the package-internal
	 *   caller gives one (ConfirmDialog: Cancel or the text box).
	 *
	 * The opener is captured in `$effect.pre` (before `focusFirst` moves focus)
	 * and restored after `tick()`: the same update that closes the layer can
	 * remove the opener (deleting the row being edited), and restoring before the
	 * DOM update would focus a node that disappears right after.
	 */
	import { onDestroy, tick, untrack } from 'svelte';
	import IconButton from './IconButton.svelte';
	import X from './icons/X.svelte';
	import {
		attachFocusTrap,
		focusablesIn,
		hasVisibleLayerAbove,
		isCloseAllowed,
		LAYER_INACTIVE_ATTR,
		liftModalLayer,
		restoreFocus,
		trackModalLayer
	} from './layering';
	import { defaultUiMessages } from './messages';
	import type { OverlayProps } from './overlay';
	import { closeOpenMenus } from './openMenus';

	interface Props extends OverlayProps {
		variant: 'modal' | 'drawer';
		/**
		 * Package-internal (ConfirmDialog.svelte): `alertdialog` for a question
		 * that interrupts the task. Default `dialog`.
		 */
		role?: 'dialog' | 'alertdialog';
		/** Package-internal: id of the element that describes the dialog (`aria-describedby`). */
		describedBy?: string;
		/**
		 * Package-internal: the element to focus on open instead of the first
		 * focusable (the ×) - ConfirmDialog's safe choice (Cancel or the text box).
		 */
		initialFocus?: (panel: HTMLElement) => HTMLElement | null | undefined;
	}

	let {
		variant,
		open,
		title,
		width,
		closeOnOverlayClick = true,
		onclose,
		onRequestClose,
		dirty = false,
		onBlockedClose,
		focusFallback,
		messages,
		headerActions,
		children,
		role = 'dialog',
		describedBy,
		initialFocus
	}: Props = $props();

	const t = $derived({ ...defaultUiMessages, ...messages });

	/** The `role="dialog"` panel - the `except` of the layer checks. */
	let panelEl: HTMLDivElement | undefined = $state();

	let overlayEl: HTMLDivElement | undefined = $state();

	/**
	 * A close request is in flight (between `onRequestClose` and the parent's
	 * answer). Blocks re-entry only within the same tick: if the parent keeps
	 * `open` true, it is cleared again so the controls keep working.
	 */
	let requesting = false;

	function requestClose(): void {
		if (!open || requesting) return;
		if (onRequestClose && !onRequestClose()) return;
		requesting = true;
		onclose?.();
		// Props are live: a parent that closed inside `onclose` is visible now.
		if (!open) panelEl?.setAttribute(LAYER_INACTIVE_ATTR, 'true');
		void tick().then(() => {
			requesting = false;
		});
	}

	function handleWindowKeydown(event: KeyboardEvent): void {
		if (!open || requesting || event.key !== 'Escape') return;
		// Promises 1-2: the listener of a layer opened earlier runs first, so
		// `defaultPrevented` alone is not enough - also yield to a layer above.
		if (event.defaultPrevented || hasVisibleLayerAbove({ except: panelEl })) return;
		event.preventDefault();
		if (!isCloseAllowed('escape', dirty)) {
			onBlockedClose?.();
			return;
		}
		requestClose();
	}

	// Only a click on the scrim itself (not one bubbling from the panel), so
	// the panel needs no stopPropagation click handler. It also yields to a
	// layer above (promise 2), like Esc: a fixed overlay nested in the panel is
	// confined to it when the panel is a containing block (an app's transform /
	// filter on it), so a click beside it lands on OUR scrim - closing here
	// would take the child down too, past its own `dirty` / `onRequestClose`.
	function handleOverlayClick(event: MouseEvent): void {
		if (!closeOnOverlayClick || event.target !== event.currentTarget) return;
		if (hasVisibleLayerAbove({ except: panelEl })) return;
		if (!isCloseAllowed('overlay', dirty)) {
			onBlockedClose?.();
			return;
		}
		requestClose();
	}

	// Promise 5: remember the opener on the open transition, give focus back
	// on the close transition (only on transitions, not on every run).
	let opener: HTMLElement | null = null;
	let openHandled = false;

	/** Still mounted for the exit motion after `open` turned false (inactive, promise 6). */
	let leaving = $state(false);
	let leaveTimer: ReturnType<typeof setTimeout> | undefined;

	/** The exit motion's length, read from the theme token (0 when unset or reduced motion). */
	function exitMs(): number {
		const node = overlayEl;
		if (!node) return 0;
		const raw = getComputedStyle(node).getPropertyValue('--banto-duration-base').trim();
		const value = Number.parseFloat(raw);
		if (!Number.isFinite(value) || value <= 0) return 0;
		if (raw.endsWith('ms')) return value;
		return raw.endsWith('s') ? value * 1000 : 0;
	}

	$effect.pre(() => {
		const isOpen = open;
		untrack(() => {
			if (isOpen === openHandled) return;
			openHandled = isOpen;
			clearTimeout(leaveTimer);
			if (isOpen) {
				leaving = false;
				// A modal layer is the only active layer (#670): menus open now
				// (a popover would stay above the scrim) are closed. Focus that
				// sat inside one goes back to the menu's trigger, not to the
				// item that is about to be hidden.
				const active = document.activeElement;
				const trigger = menuTriggerFor(active, closeOpenMenus(document, panelEl));
				opener = trigger ?? (active instanceof HTMLElement ? active : null);
			} else {
				const previous = opener;
				opener = null;
				const ms = exitMs();
				if (ms > 0) {
					leaving = true;
					leaveTimer = setTimeout(() => (leaving = false), ms);
				}
				void tick().then(() => restoreFocus(previous, () => focusFallback?.()));
			}
		});
	});

	onDestroy(() => clearTimeout(leaveTimer));

	// Promises 4 and 8 while open (`panelEl` is bound inside `{#if open}`): the
	// focus trap, and everything outside the panel `inert`. Both end the moment
	// `open` turns false - before the `tick()` above gives focus back to an
	// opener that was inert until then.
	$effect(() => {
		if (!open) return;
		const node = panelEl;
		if (!node) return;
		const detachTrap = attachFocusTrap(node);
		// Opened last = on top, also on screen: among the layers that share `--banto-z-modal`
		// the registration decides, but equal z-indexes paint in document order (a Modal that
		// sits before an open Drawer in the DOM). The lift is for the paint only - the rules
		// compare tracked layers without it, so a third sibling is on top like the second was -
		// and stays through the exit motion.
		const overlay = untrack(() => overlayEl);
		overlay?.style.removeProperty('--overlay-lift');
		const release = trackModalLayer(node);
		liftModalLayer(node, (lift) => {
			if (lift > 0) overlay?.style.setProperty('--overlay-lift', String(lift));
		});
		// Focus first AFTER the registration and the lift (both leave the backdrop up to date,
		// synchronously): a sibling container (a portal) that was already inert behind another
		// modal is handed back, and the browser refuses focus into an inert subtree. Also
		// covers a reopen during the exit motion.
		untrack(() => focusFirst(node));
		return () => {
			release();
			detachTrap();
		};
	});

	/** The trigger of the menu `active` was in (Menu marks it `aria-expanded`), or null. */
	function menuTriggerFor(active: Element | null, closed: HTMLElement[]): HTMLElement | null {
		if (!closed.some((menu) => menu.contains(active))) return null;
		return document.querySelector<HTMLElement>('[aria-haspopup="menu"][aria-expanded="true"]');
	}

	function focusFirst(node: HTMLElement): void {
		(initialFocus?.(node) ?? focusablesIn(node)[0] ?? node).focus();
	}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if open || leaving}
	<div
		class={[
			'overlay',
			{
				'overlay--drawer': variant === 'drawer',
				'overlay--modal': variant === 'modal',
				leaving: !open
			}
		]}
		inert={!open}
		role="presentation"
		onclick={handleOverlayClick}
		bind:this={overlayEl}
	>
		<div
			class={[
				'panel',
				{ 'panel--drawer': variant === 'drawer', 'panel--modal': variant === 'modal' }
			]}
			bind:this={panelEl}
			{role}
			data-layer-inactive={open ? undefined : 'true'}
			aria-modal="true"
			aria-label={title}
			aria-describedby={describedBy}
			style:width
		>
			<div class="header">
				{#if title}<h3 class="banto-title-plate">
						<span class="banto-title-plate__text">{title}</span>
					</h3>{/if}
				{#if headerActions}
					<span class="header-actions">{@render headerActions()}</span>
				{/if}
				<span class="close">
					<IconButton label={t.overlayClose()} icon={X} size="sm" onclick={() => requestClose()} />
				</span>
			</div>
			<div class="body">
				{@render children?.()}
			</div>
		</div>
	</div>
{/if}

<style>
	.overlay {
		position: fixed;
		inset: 0;
		/* `--overlay-lift`: set while a layer opened earlier shares the z-index (see the script). */
		z-index: calc(var(--banto-z-modal) + var(--overlay-lift, 0));
		display: flex;
		background: var(--banto-scrim);
		opacity: 1;
		transition: opacity var(--banto-duration-fast) var(--banto-ease-out);
	}

	/* Exit: fade the scrim and move the panel back out while still mounted. */
	.overlay.leaving {
		opacity: 0;
		pointer-events: none;
	}

	@starting-style {
		.overlay {
			opacity: 0;
		}
	}

	.overlay--drawer {
		justify-content: flex-end;
	}

	.overlay--modal {
		align-items: center;
		justify-content: center;
		padding: var(--banto-space-6);
	}

	.panel {
		display: flex;
		flex-direction: column;
		max-width: calc(100vw - 2rem);
		background: var(--banto-surface-overlay);
		color: var(--banto-text);
		box-shadow: var(--banto-shadow-lg);
		/* Glass preset: no-op under standard (--banto-backdrop: none). */
		-webkit-backdrop-filter: var(--banto-backdrop, none);
		backdrop-filter: var(--banto-backdrop, none);
		transition: transform var(--banto-duration-base) var(--banto-ease-out);
	}

	/* A Modal stacked in the body is a fixed descendant, and a `backdrop-filter` here
	   would confine it to this panel (same reason as `transform: none` below).
	   No blur while one is open; the surface is opaque and under its scrim. */
	.panel:has(:global([aria-modal='true']:not([popover]))) {
		-webkit-backdrop-filter: none;
		backdrop-filter: none;
	}

	/* Motion distances are local, like Menu (-4px) / ToastHost (24px) /
	   CommandPalette (0.98); durations and easing come from the theme. The
	   resting state is `transform: none` on purpose: any other transform makes
	   the panel the containing block of fixed descendants, so a Modal placed in
	   the body would be confined to the panel in every theme. Only the entry
	   (@starting-style) and the exit (.leaving) move the panel. */
	.panel--drawer {
		height: 100%;
		border-left: var(--banto-border-width) solid var(--banto-border);
		transform: none;
	}

	.leaving .panel--drawer {
		transform: translateX(48px);
	}

	.panel--modal {
		max-height: calc(100vh - 3rem);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		transform: none;
	}

	.leaving .panel--modal {
		transform: scale(0.96);
	}

	@starting-style {
		.panel--drawer {
			transform: translateX(48px);
		}

		.panel--modal {
			transform: scale(0.96);
		}
	}

	/* Narrow viewport / large text (WCAG 1.4.10, #1044): the margins around and
	   inside a modal leave the content a few dozen px, so they shrink. */
	@media (max-width: 480px) {
		.overlay--modal {
			padding: var(--banto-space-2);
		}

		.panel--modal {
			max-width: calc(100vw - 2 * var(--banto-space-2));
		}

		.panel--modal .header {
			padding: var(--banto-space-3);
		}

		.panel--modal .body {
			padding: var(--banto-space-3);
		}
	}

	.header {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-3);
		padding: var(--banto-space-4) var(--banto-space-5);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
	}

	.header h3 {
		margin: 0;
		font-size: var(--banto-font-size-base);
	}

	/* control-room preset (Issue #1000): a cyan frame with a little glow on the
	   modal, and the title on the public .banto-title-plate (@banto/theme). The
	   body keeps the opaque overlay surface. */
	:global([data-banto-preset='control-room'])
		.panel--modal:not(
			:global(
				:where(
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room']),
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room'])
						*
				)
			)
		) {
		border-color: var(--banto-control-room-accent);
		box-shadow: var(--banto-shadow-lg), var(--banto-control-room-glow);
	}

	:global([data-banto-preset='control-room'])
		.panel--drawer:not(
			:global(
				:where(
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room']),
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room'])
						*
				)
			)
		) {
		border-left-color: var(--banto-control-room-accent);
	}

	:global([data-banto-preset='control-room'])
		.header:not(
			:global(
				:where(
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room']),
					[data-banto-preset='control-room']
						[data-banto-preset]:not([data-banto-preset='control-room'])
						*
				)
			)
		) {
		border-bottom-color: var(--banto-control-room-line);
	}

	/* Keeps the × at the right edge when there is no title. */
	.close {
		margin-left: auto;
		display: inline-flex;
	}

	/* `headerActions` (#591) sit right before the ×, pushed right with it. */
	.header-actions {
		margin-left: auto;
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-1);
	}

	.header-actions + .close {
		margin-left: 0;
	}

	.body {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: var(--banto-space-4) var(--banto-space-5) var(--banto-space-6);
	}
</style>
