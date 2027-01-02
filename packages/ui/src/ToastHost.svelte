<script lang="ts">
	/**
	 * Toast stack (ADR-0018 §8, phase 2c): displays a `createToastStore()`
	 * store, mounted once in the app's root layout. Fixed bottom-right by
	 * default; move it with the CSS custom properties `--banto-toast-right` /
	 * `--banto-toast-bottom` (default `1rem`) set on an ancestor. Whatever
	 * occupies the bottom of the screen for a while (the grid's bulk bar in
	 * `@banto/grid-svelte`) sets `--banto-toast-avoid-bottom`, the height from the
	 * viewport's bottom edge to its top: the stack stands above it, without
	 * overwriting the offset above, and is no higher than the room left there.
	 *
	 * Announcements: two persistent live regions, so assistive tech sees the
	 * regions exist before a toast lands in them - `error` / `warning` go to
	 * a `role="alert"` (assertive) region, `success` / `info` to a
	 * `role="status"` (polite) one. Each toast may carry an action button
	 * (banto-hub's undo, standard here) and always a close button; both are
	 * plain focusable buttons. The look follows admin-template (tint per
	 * kind, slide-in from the right, glass opt-in via `--banto-backdrop`).
	 *
	 * Toasts can stay (an `error` does by default, #1326), so the stack is at
	 * most half the viewport high (less when something at the bottom lifts it). The `alert` region is above the `status`
	 * region and each scrolls on its own (newest at the bottom), so a new
	 * success/info toast, which times out, is in view however many errors
	 * wait and wherever the user has scrolled them. A close button that has
	 * the focus hands it to the same message pushed again. While a
	 * modal is open its buttons are inert, so the whole toast lets clicks and
	 * taps through to what it covers.
	 */
	import { tick } from 'svelte';
	import { defaultUiMessages, type UiMessages } from './messages';
	import type { Toast, ToastStore } from './toast.svelte';

	interface Props {
		/** The store to display (from `createToastStore()`). */
		store: ToastStore;
		/** Text overrides (layer 1 i18n): `toastClose`. Defaults: `defaultUiMessages`. */
		messages?: UiMessages;
	}

	let { store, messages }: Props = $props();

	const t = $derived({ ...defaultUiMessages, ...messages });

	const urgent = (toast: Toast) => toast.kind === 'error' || toast.kind === 'warning';
	const polite = $derived(store.toasts.filter((toast) => !urgent(toast)));
	const assertive = $derived(store.toasts.filter(urgent));

	let host: HTMLDivElement | undefined = $state();

	const rendered = () => [...(host?.querySelectorAll<HTMLElement>('.toast') ?? [])];

	// The same error pushed again is a new toast (so it is announced again):
	// the old element goes, and with it the focus on its close button. Before
	// the DOM is updated, note what was focused; after it, focus the new one.
	$effect.pre(() => {
		const toasts = store.toasts;
		const focused = document.activeElement;
		if (!host || !focused?.matches('.close') || !host.contains(focused)) return;
		const old = focused.closest<HTMLElement>('.toast');
		if (!old || toasts.some((toast) => toast.id === old.dataset.toastId)) return;
		const shown = new Set(rendered().map((element) => element.dataset.toastId));
		const next = [...toasts]
			.reverse()
			.find(
				(toast) =>
					!shown.has(toast.id) &&
					toast.kind === old.dataset.kind &&
					toast.message === old.querySelector('.message')?.textContent
			);
		if (!next) return;
		void tick().then(() => {
			rendered()
				.find((element) => element.dataset.toastId === next.id)
				?.querySelector<HTMLElement>('.close')
				?.focus();
		});
	});
</script>

{#snippet toastItem(toast: Toast)}
	<div class="toast {toast.kind}" data-kind={toast.kind} data-toast-id={toast.id}>
		<span class="message">{toast.message}</span>
		{#if toast.action}
			<button
				type="button"
				class="action"
				data-testid={`toast-action-${toast.id}`}
				onclick={toast.action.onAction}
			>
				{toast.action.label}
			</button>
		{/if}
		<button
			type="button"
			class="close"
			onclick={() => store.dismiss(toast.id)}
			aria-label={t.toastClose()}
		>
			×
		</button>
	</div>
{/snippet}

<!-- Live regions: while a modal is open the text is still announced, the buttons are inert (layering.ts). -->
<div class="toast-host" bind:this={host}>
	<div class={['toast-scroll urgent', { empty: assertive.length === 0 }]}>
		<div class="toast-group" role="alert" aria-live="assertive">
			{#each assertive as toast (toast.id)}
				{@render toastItem(toast)}
			{/each}
		</div>
	</div>
	<div class={['toast-scroll', { empty: polite.length === 0 }]}>
		<div class="toast-group" role="status" aria-live="polite">
			{#each polite as toast (toast.id)}
				{@render toastItem(toast)}
			{/each}
		</div>
	</div>
</div>

<style>
	/* Only the toasts themselves take the pointer. */
	.toast-host {
		--toast-bleed: 32px;
		position: fixed;
		right: var(--banto-toast-right, var(--banto-space-4));
		/* The fallback is negative: without anything to avoid, the offset wins. */
		--toast-bottom: max(
			var(--banto-toast-bottom, var(--banto-space-4)),
			calc(var(--banto-toast-avoid-bottom, -100vh) + var(--banto-space-2))
		);
		/* Never past the top of the screen, however high the stack is lifted. */
		--toast-room: min(50vh, calc(100vh - var(--toast-bottom) - var(--banto-space-2)));
		bottom: var(--toast-bottom);
		display: flex;
		flex-direction: column;
		z-index: var(--banto-z-toast);
		max-width: 320px;
		max-height: var(--toast-room);
		pointer-events: none;
	}

	/* The padding (taken back by the margin) leaves room for the shadows
	   (`--banto-shadow-lg`) inside the scrolling box. `column-reverse` keeps
	   the scroll at the bottom, where the newest is. */
	.toast-scroll {
		display: flex;
		flex-direction: column-reverse;
		box-sizing: border-box;
		margin: calc(-1 * var(--toast-bleed));
		padding: var(--toast-bleed);
		overflow: hidden auto;
	}

	/* The `status` region keeps its height (up to half of the stack while
	   errors wait below the limit); the `alert` region takes what is left. */
	.toast-scroll.urgent {
		flex: 0 1 auto;
		min-height: 0;
	}

	.toast-scroll:not(.urgent) {
		flex: none;
		max-height: calc(var(--toast-room) / 2 + 2 * var(--toast-bleed));
	}

	.toast-scroll.urgent.empty + .toast-scroll {
		max-height: calc(var(--toast-room) + 2 * var(--toast-bleed));
	}

	/* The gap between the two live regions only exists while both show toasts. */
	.toast-scroll:not(.empty) + .toast-scroll:not(.empty) {
		margin-top: calc(var(--banto-space-2) - var(--toast-bleed));
	}

	.toast-group {
		display: flex;
		flex: none;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	.toast {
		pointer-events: auto;
		display: flex;
		align-items: center;
		gap: var(--banto-space-3);
		padding: var(--banto-space-3) var(--banto-space-3);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface-overlay);
		border: var(--banto-border-width) solid var(--banto-border);
		border-left-width: 4px;
		border-left-color: var(--banto-border-strong);
		box-shadow: var(--banto-shadow-lg);
		font-size: var(--banto-font-size-md);
		color: var(--banto-text);
		/* Glass preset (spec M12): no-op under standard (--banto-backdrop:
		   none), same opt-in as CommandPalette's overlay. */
		-webkit-backdrop-filter: var(--banto-backdrop, none);
		backdrop-filter: var(--banto-backdrop, none);
		/* Slide-in from the right (design.md §11.2). Finite animation driven
		   entirely by the duration token, so prefers-reduced-motion (which
		   zeroes --banto-duration-base in banto.css) collapses it to an
		   instant appearance with no extra media query needed here. */
		animation: banto-toast-in var(--banto-duration-base) var(--banto-ease-spring);
	}

	.toast.success {
		background:
			linear-gradient(var(--banto-success-tint), var(--banto-success-tint)),
			var(--banto-surface-overlay);
		border-left-color: var(--banto-success-solid);
		color: var(--banto-success-tint-text);
	}

	.toast.error {
		background:
			linear-gradient(var(--banto-danger-tint), var(--banto-danger-tint)),
			var(--banto-surface-overlay);
		border-left-color: var(--banto-danger-solid);
		color: var(--banto-danger-tint-text);
	}

	.toast.warning {
		/* No --banto-warning-solid token (only danger/success have a -solid
		   variant); the base --banto-warning accent plays that role, paired
		   with the warning tint/tint-text (theme Appendix A.3). */
		background:
			linear-gradient(var(--banto-warning-tint), var(--banto-warning-tint)),
			var(--banto-surface-overlay);
		border-left-color: var(--banto-warning);
		color: var(--banto-warning-tint-text);
	}

	.toast.info {
		/* No --banto-primary-tint token exists (plan Appendix A.3 only defines
		   tint pairs for danger/success/warning) - same color-mix fallback
		   StatusBadge's `info` variant already uses. */
		background: color-mix(in srgb, var(--banto-primary) 16%, var(--banto-surface-overlay));
		border-left-color: var(--banto-primary);
		color: var(--banto-primary);
	}

	/* Under a modal (layering.ts made the buttons inert) the toast cannot be
	   operated, so it must not block the dialog behind it either. */
	.toast:has(> :global(button[inert])) {
		pointer-events: none;
	}

	.message {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	/* Action button (banto-hub's undo): outlined in the toast's own text
	   colour so it reads on every tint, same hover / focus language as the
	   close button. */
	.action {
		flex: none;
		border: var(--banto-border-width) solid color-mix(in srgb, currentColor 45%, transparent);
		border-radius: var(--banto-radius-sm);
		background: none;
		color: inherit;
		cursor: pointer;
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		padding: var(--banto-space-1) var(--banto-space-2);
		white-space: nowrap;
		transition: background var(--banto-duration-fast) var(--banto-ease-out);
	}

	.action:hover {
		background: color-mix(in srgb, currentColor 14%, transparent);
	}

	.action:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}

	.close {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		border: none;
		background: none;
		color: inherit;
		opacity: 0.65;
		cursor: pointer;
		font-size: var(--banto-font-size-base);
		line-height: 1;
		padding: var(--banto-space-1);
		border-radius: var(--banto-radius-sm);
		transition:
			opacity var(--banto-duration-fast) var(--banto-ease-out),
			background var(--banto-duration-fast) var(--banto-ease-out);
	}

	.close:hover {
		opacity: 1;
		background: color-mix(in srgb, currentColor 14%, transparent);
	}

	.close:focus-visible {
		outline: none;
		opacity: 1;
		box-shadow: var(--banto-focus-ring);
	}

	@keyframes banto-toast-in {
		from {
			opacity: 0;
			transform: translateX(24px);
		}
		to {
			opacity: 1;
			transform: translateX(0);
		}
	}
</style>
