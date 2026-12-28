<script lang="ts">
	import { page } from '$app/state';
	import { PageHeader } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { itemsResource } from '#lib/banto/resources/items.js';
	import ResourceDetail from '#lib/resource/ResourceDetail.svelte';

	// #1359: "duplicate" opens `/items/new?from=<id>`.
	const from = $derived(page.url.searchParams.get('from'));
</script>

<div class="page">
	<PageHeader hideTitle title={m['resource.createTitle']({ resource: itemsResource.label })} />

	<!-- The (app) layout does not key on the query: rebuild the form when `from` changes. -->
	{#key from}
		<ResourceDetail resource={itemsResource} id={null} copyFrom={from} />
	{/key}
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
		/* Readable form width (design.md §Phase 4), not the full page width. */
		max-width: 720px;
	}
</style>
