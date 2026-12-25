<script lang="ts">
	/**
	 * A failed read in place of a screen's content (Issue #1326): the same text
	 * as `ResourceLoadError` (the banner above content that stays) and a reload.
	 */
	import type { ProviderError } from '@banto/admin-core';
	import { ErrorState } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { isInternalFailure, loadFailureDescription, loadFailureDetail } from './loadFailure';

	interface Props {
		error: ProviderError;
		onReload: () => void;
	}

	let { error, onReload }: Props = $props();
</script>

<ErrorState
	title={m['resource.loadError']()}
	description={isInternalFailure(error)
		? (loadFailureDetail(error) ?? undefined)
		: loadFailureDescription(error, m['resource.loadErrorDesc']())}
>
	{#snippet action()}
		<button type="button" class="banto-btn banto-btn--secondary" onclick={onReload}>
			{m['common.reload']()}
		</button>
	{/snippet}
</ErrorState>
