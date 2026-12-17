<script lang="ts">
	/**
	 * What a tab shows while a language trial that was on screen is over and the
	 * page is waiting to be loaded again (Issue #1266, ADR-0044 "試し表示",
	 * `#lib/banto/messageTrial.ts` state `leaving`, `messageTrialReload.ts`).
	 *
	 * The texts of the trial have left the memory, but what is already drawn
	 * still has them (they were "in preparation": nobody else may see them).
	 * So from the call that ended the trial the screen is hidden - the root
	 * layout sets `data-message-trial-leaving` on `<html>` in the very call, and
	 * the rules below do the hiding (`display: none`, so it is also out of the
	 * accessibility tree) - and only this notice is shown, in the usual texts.
	 * Nothing is unmounted: the logout's sequence and a navigation under way
	 * keep running underneath until the reload.
	 *
	 * - Rendered by the root layout only while `leaving`; the hidden things are
	 *   everything else under `#banto-root` (shell, page, error page, login,
	 *   toasts, confirmation dialogs - the layout's own children) and whatever
	 *   sits in `<body>` outside it (SvelteKit's route announcer, which holds
	 *   the page's title). Popups, menus and dialogs are drawn inside those.
	 * - Its text is in the locale of the STORED choice (`chosenLocale()`), as the
	 *   band's: `lang` says so.
	 * - The reload button is here because a page with unsaved input makes the
	 *   browser ask before the automatic reload; if that is declined the hidden
	 *   page would stay without a way out. The sentence is the heading the focus
	 *   moves to (what was focused is hidden now); not a live region, as it sits
	 *   next to a button (Issue #1055).
	 */
	import * as m from '#lib/paraglide/messages.js';
	import { chosenLocale } from '#lib/banto/displayLanguage.js';

	const own = { locale: chosenLocale() };
	let heading = $state<HTMLElement>();

	$effect(() => {
		heading?.focus({ preventScroll: true });
	});
</script>

<div class="trial-leaving" lang={own.locale} data-message-trial-leaving-notice>
	<h1 tabindex="-1" bind:this={heading} data-testid="message-trial-leaving-text">
		{m['messageOverrides.trialLeaving']({}, own)}
	</h1>
	<button
		type="button"
		class="banto-btn banto-btn--secondary"
		data-testid="message-trial-leaving-reload"
		onclick={() => location.reload()}
	>
		{m['messageOverrides.trialReload']({}, own)}
	</button>
</div>

<style>
	.trial-leaving {
		min-height: 100vh;
		display: grid;
		place-items: center;
		align-content: center;
		gap: var(--banto-space-3);
		padding: var(--banto-space-4);
		text-align: center;
		color: var(--banto-text-muted);
		background: var(--banto-bg);
	}
	h1 {
		margin: 0;
		font-size: var(--banto-font-size-lg);
		font-weight: inherit;
		color: var(--banto-text);
		overflow-wrap: anywhere;
	}
	h1:focus {
		outline: none;
	}

	/* Everything but the notice goes (see the module doc). Applied by the
	   attribute the root layout puts on <html> synchronously, not by a render. */
	:global(html[data-message-trial-leaving] #banto-root > :not([data-message-trial-leaving-notice])),
	:global(html[data-message-trial-leaving] body > :not(#banto-root)) {
		display: none !important;
	}
</style>
