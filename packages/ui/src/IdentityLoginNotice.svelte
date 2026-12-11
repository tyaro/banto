<script lang="ts">
	/**
	 * The login screen's notice for a login a joining app refused (Issue #1195
	 * 段 B5c, ADR-0042): the issuer was not reached (`identity_unreachable` -
	 * try again later), or its answer could not be verified
	 * (`identity_unverified` - tell an administrator). `kind` is the login
	 * result's `errorKind`; for anything else (`undefined`, a wrong password,
	 * an own account's `503`) this draws nothing, and the login page shows
	 * its own error as before.
	 *
	 * `role="alert"`: it appears as the answer to the user's submit. A login
	 * page that already has an alert of its own uses `identityLoginText`
	 * there instead of adding this one.
	 */
	import CircleAlert from './icons/CircleAlert.svelte';
	import TriangleAlert from './icons/TriangleAlert.svelte';
	import { identityLoginText } from './identity';
	import type { UiMessages } from './messages';

	interface Props {
		kind: unknown;
		messages?: UiMessages;
		class?: string;
	}

	let { kind, messages, class: className }: Props = $props();

	const text = $derived(identityLoginText(kind, messages));
</script>

{#if text !== undefined}
	<div
		class={['banto-identity-login', className]}
		role="alert"
		data-kind={kind}
		data-testid="identity-login-notice"
	>
		<span class="icon" aria-hidden="true">
			{#if kind === 'identity_unverified'}
				<CircleAlert size={20} />
			{:else}
				<TriangleAlert size={20} />
			{/if}
		</span>
		<p>{text}</p>
	</div>
{/if}

<style>
	.banto-identity-login {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-2);
		padding: var(--banto-space-3);
		border-radius: var(--banto-radius-md);
		background: var(--banto-warning-tint);
		color: var(--banto-warning-tint-text);
	}

	.banto-identity-login[data-kind='identity_unverified'] {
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
</style>
