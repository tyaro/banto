<script lang="ts">
	/**
	 * The band of a tab that tries an added language out (Issue #1266, ADR-0044
	 * "試し表示"; `#lib/banto/messageTrial.ts`): which language, that it is this
	 * tab only, and the way out - on every screen, for as long as it lasts.
	 * Renders nothing on any other tab.
	 *
	 * - Mounted by the shell under its header (`(app)/+layout.svelte`) and by the
	 *   root layout for the screens without a shell (login, a popped-out panel).
	 *   It stays in the flow and sticks below the header, so it never covers the
	 *   page; its height is published as `--banto-trial-band-height` for the
	 *   launcher bar that sits at the top.
	 * - Its texts are under `messageOverrides.`, the prefix that is never
	 *   overridden, and are asked for in the locale of the STORED choice
	 *   (`chosenLocale()`), not the tried language's fallback: the way out reads
	 *   as it did before the trial, whatever is being tried. The
	 *   administrator's name for the language is plain text. `lang` says so to a
	 *   screen reader: the page itself is in the tried language.
	 * - Not a live region (it holds buttons, Issue #1055), and not printed.
	 * - It also ends the trial when the session does (a logout, an expired
	 *   session, another user): the texts leave the memory at once, and the page
	 *   is reloaded as soon as the logout's own sequence and any navigation are
	 *   over (`logout.svelte.ts`), so nothing of the language stays on the login
	 *   screen or for the next user.
	 */
	import { getSessionController } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { chosenLocale } from '#lib/banto/displayLanguage.js';
	import { isLeavingForLogin } from '#lib/banto/logout.svelte.js';
	import { reopenWithMessages } from '#lib/banto/messageOverridesLoader.js';
	import { endMessageTrial, messageTrial, trialSessionEnded } from '#lib/banto/messageTrial.js';
	import { isNavigationSettled } from '#lib/banto/navigationSettled.svelte.js';

	/** Fixed for the page: a trial starts and ends with a page load. */
	const trial = messageTrial();
	const own = { locale: chosenLocale() };
	let dismissed = $state(false);
	let height = $state(0);

	const SETTLE_POLL_MS = 50;
	const SETTLE_MAX_MS = 10_000;

	async function reloadWhenSettled(): Promise<void> {
		for (
			let waited = 0;
			waited < SETTLE_MAX_MS && (isLeavingForLogin() || !isNavigationSettled());
			waited += SETTLE_POLL_MS
		) {
			await new Promise((resolve) => setTimeout(resolve, SETTLE_POLL_MS));
		}
		location.reload();
	}

	$effect(() => {
		if (trial.status !== 'on' && trial.status !== 'failed') return;
		const { status, owner } = getSessionController().snapshot;
		if (trialSessionEnded({ status, owner }) && endMessageTrial()) void reloadWhenSettled();
	});

	$effect(() => {
		if (trial.status === 'off' || dismissed) return;
		const root = document.documentElement;
		root.style.setProperty('--banto-trial-band-height', `${height}px`);
		return () => root.style.removeProperty('--banto-trial-band-height');
	});
</script>

{#if trial.status !== 'off' && !dismissed}
	<aside
		class="trial-band"
		class:trial-band--problem={trial.status !== 'on'}
		lang={own.locale}
		aria-label={m['messageOverrides.trialRegion']({}, own)}
		data-testid="message-trial-band"
		data-trial={trial.status}
		bind:offsetHeight={height}
	>
		<p class="message" data-testid="message-trial-text">
			{#if trial.status === 'on'}
				{m['messageOverrides.trialBand']({ name: trial.name }, own)}
			{:else if trial.status === 'failed'}
				{m['messageOverrides.trialFailed']({ code: trial.code }, own)}
			{:else if trial.reason === 'gone'}
				{m['messageOverrides.trialEndedGone']({ code: trial.code }, own)}
			{:else}
				{m['messageOverrides.trialEndedMismatch']({}, own)}
			{/if}
		</p>
		{#if trial.status === 'failed'}
			<button
				type="button"
				class="banto-btn banto-btn--secondary banto-btn--sm"
				data-testid="message-trial-reload"
				onclick={() => location.reload()}
			>
				{m['messageOverrides.trialReload']({}, own)}
			</button>
		{/if}
		{#if trial.status === 'ended'}
			<button
				type="button"
				class="banto-btn banto-btn--secondary banto-btn--sm"
				data-testid="message-trial-dismiss"
				onclick={() => (dismissed = true)}
			>
				{m['messageOverrides.trialDismiss']({}, own)}
			</button>
		{:else}
			<button
				type="button"
				class="banto-btn banto-btn--secondary banto-btn--sm"
				data-testid="message-trial-end"
				onclick={() => reopenWithMessages('custom')}
			>
				{m['messageOverrides.trialEnd']({}, own)}
			</button>
		{/if}
	</aside>
{/if}

<style>
	.trial-band {
		/* In the flow (it never covers the page) and pinned below the shell's
		   header while the page scrolls; `--banto-trial-band-top` is the header's
		   height where there is one. */
		position: sticky;
		top: var(--banto-trial-band-top, 0px);
		z-index: calc(var(--banto-z-header) - 1);
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2) var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-5);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		/* Opaque under the tint: the page scrolls below it. */
		background:
			linear-gradient(var(--banto-info-tint), var(--banto-info-tint)), var(--banto-surface);
		color: var(--banto-info-tint-text);
		font-size: var(--banto-font-size-md);
	}

	.trial-band--problem {
		background:
			linear-gradient(var(--banto-warning-tint), var(--banto-warning-tint)), var(--banto-surface);
		color: var(--banto-warning-tint-text);
	}

	.message {
		flex: 1 1 12rem;
		min-width: 0;
		margin: 0;
		overflow-wrap: anywhere;
	}

	@media print {
		.trial-band {
			display: none;
		}
	}
</style>
