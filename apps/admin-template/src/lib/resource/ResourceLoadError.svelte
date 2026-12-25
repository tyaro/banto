<script lang="ts">
	/**
	 * The list's failed-read banner, shared by both paging modes: fixed
	 * sentence, what the failure says (Issue #1328) and a reload.
	 */
	import type { ProviderError } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { isInternalFailure, isRefusal, loadFailureDetail } from './loadFailure';

	interface Props {
		error: ProviderError;
		onReload: () => void;
	}

	let { error, onReload }: Props = $props();

	const detail = $derived(loadFailureDetail(error));
</script>

<div class="load-error">
	<p role="alert">
		<strong>{m['resource.loadError']()}</strong>
		{#if !isInternalFailure(error) && !isRefusal(error)}
			<span>{m['resource.loadErrorDesc']()}</span>
		{/if}
		{#if detail !== null}<span>{detail}</span>{/if}
	</p>
	<button type="button" class="banto-btn banto-btn--secondary" onclick={onReload}>
		{m['common.reload']()}
	</button>
</div>

<style>
	.load-error {
		flex: 0 0 auto;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-3);
		margin: 0 0 var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-danger-solid);
		border-radius: var(--banto-radius-sm);
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
		font-size: var(--banto-font-size-md);
	}

	p {
		margin: 0;
		min-width: 0;
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-2);
		overflow-wrap: anywhere;
	}
</style>
