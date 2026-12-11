<script lang="ts">
	/**
	 * "Users are managed in <name>" (Issue #1195 段 B5c, ADR-0042): what a
	 * joining app shows in place of its own users screen - it has no accounts
	 * of its own to edit. `management` is `AuthProvider.status()`'s
	 * `userManagement`; an app that did not configure one draws nothing here
	 * (the host's `{#if}`).
	 *
	 * - The link appears only for a plain `http(s)` URL (`safeManagementUrl`).
	 *   It opens a new tab; `onopen` takes the click over instead (a Tauri app
	 *   hands the URL to its opener).
	 * - Not a live region: it is part of the page, read where it stands.
	 * - Text comes from `messages` (docs/conventions.md §13).
	 */
	import Info from './icons/Info.svelte';
	import { safeManagementUrl, type UserManagementPlace } from './identity';
	import { defaultUiMessages, type UiMessages } from './messages';

	interface Props {
		management: UserManagementPlace;
		/** Called with the URL instead of following the link. */
		onopen?: (url: string) => void;
		messages?: UiMessages;
		class?: string;
	}

	let { management, onopen, messages, class: className }: Props = $props();

	const t = $derived({ ...defaultUiMessages, ...messages });
	const url = $derived(safeManagementUrl(management.url));

	function handleClick(event: MouseEvent) {
		if (!onopen || url === undefined) return;
		event.preventDefault();
		onopen(url);
	}
</script>

<div class={['banto-user-management', className]} data-testid="user-management-notice">
	<span class="icon" aria-hidden="true"><Info size={20} /></span>
	<div class="body">
		<p>{t.userManagementNotice(management.name)}</p>
		{#if url !== undefined}
			<a href={url} target="_blank" rel="noopener noreferrer" onclick={handleClick}>
				{t.userManagementOpen(management.name)}
			</a>
		{/if}
	</div>
</div>

<style>
	.banto-user-management {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-3);
		padding: var(--banto-space-4);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		background: var(--banto-info-tint);
		color: var(--banto-info-tint-text);
	}

	.icon {
		display: inline-flex;
		flex: none;
	}

	.body {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--banto-space-2);
		min-width: 0;
	}

	p {
		margin: 0;
		overflow-wrap: anywhere;
	}

	a {
		color: inherit;
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	a:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: var(--banto-border-width-strong);
	}
</style>
