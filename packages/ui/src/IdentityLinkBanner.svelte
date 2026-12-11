<script lang="ts">
	/**
	 * The band of a joining app's logged-in screen (Issue #1195 段 B5c,
	 * ADR-0042): shown while the session's link to the issuer is `unreachable`
	 * (permission changes have not arrived) or `unverified` (requests are
	 * refused), with when the issuer last vouched for the session. `status`
	 * and `verifiedAt` are `@banto/admin-core`'s `createIdentityLinkMonitor`
	 * as they are; `verified` / `null` draw nothing.
	 *
	 * Announcing (the monitor re-reads every minute; the band must not be read
	 * out every minute):
	 * - the visible band is NOT a live region;
	 * - a visually hidden `role="status"` region is always in the DOM and gets
	 *   text only when `status` CHANGES: to `unreachable` / `unverified` (also
	 *   on the first reading), and back to `verified` (`identityLinkRestored`).
	 *   A re-read with the same status, a moving time, and `null` -> `verified`
	 *   announce nothing; going to `null` (logout) empties it.
	 * - the time is never part of the announcement.
	 *
	 * Text comes from `messages` (docs/conventions.md §13); `formatTime`
	 * replaces the default `Intl` date-time (medium date, short time).
	 */
	import CircleAlert from './icons/CircleAlert.svelte';
	import TriangleAlert from './icons/TriangleAlert.svelte';
	import type { IdentityLinkState } from './identity';
	import { defaultUiMessages, type UiMessages } from './messages';

	interface Props {
		status: IdentityLinkState | null;
		/** Epoch ms; without it the time line is left out. */
		verifiedAt?: number | null;
		formatTime?: (at: number) => string;
		messages?: UiMessages;
		class?: string;
	}

	let { status, verifiedAt = null, formatTime, messages, class: className }: Props = $props();

	const t = $derived({ ...defaultUiMessages, ...messages });
	const shown = $derived(status === 'unreachable' || status === 'unverified' ? status : null);
	const text = $derived(
		shown === 'unreachable'
			? t.identityLinkUnreachable()
			: shown === 'unverified'
				? t.identityLinkUnverified()
				: ''
	);
	const time = $derived.by(() => {
		if (verifiedAt === null || !Number.isFinite(verifiedAt)) return null;
		if (formatTime) return formatTime(verifiedAt);
		return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(
			verifiedAt
		);
	});

	let announcement = $state('');
	let announced: IdentityLinkState | null | undefined;
	$effect(() => {
		const next = status ?? null;
		if (next === announced) return;
		const troubled = announced === 'unreachable' || announced === 'unverified';
		if (next === 'unreachable') announcement = t.identityLinkUnreachable();
		else if (next === 'unverified') announcement = t.identityLinkUnverified();
		else if (next === 'verified' && troubled) announcement = t.identityLinkRestored();
		else announcement = '';
		announced = next;
	});
</script>

{#if shown !== null}
	<div
		class={['banto-identity-link', className]}
		data-status={shown}
		data-testid="identity-link-banner"
	>
		<span class="icon" aria-hidden="true">
			{#if shown === 'unverified'}
				<CircleAlert size={20} />
			{:else}
				<TriangleAlert size={20} />
			{/if}
		</span>
		<p class="text">{text}</p>
		{#if time !== null}
			<p class="time">{t.identityLinkVerifiedAt(time)}</p>
		{/if}
	</div>
{/if}
<span class="visually-hidden" role="status" aria-live="polite">{announcement}</span>

<style>
	/* Wraps instead of clipping at 320px or with 200% text. */
	.banto-identity-link {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-start;
		gap: var(--banto-space-1) var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-4);
		background: var(--banto-warning-tint);
		color: var(--banto-warning-tint-text);
	}

	.banto-identity-link[data-status='unverified'] {
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
	}

	.icon {
		display: inline-flex;
		flex: none;
	}

	p {
		margin: 0;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.text {
		flex: 1 1 16rem;
		font-weight: 600;
	}

	.time {
		flex: none;
		font-size: var(--banto-font-size-sm);
	}

	.visually-hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}
</style>
