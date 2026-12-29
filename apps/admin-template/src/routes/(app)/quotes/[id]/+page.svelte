<script lang="ts">
	import { page } from '$app/state';
	import { PageHeader } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { quotesResource } from '#lib/banto/resources/quotes.js';
	import ResourceDetail from '#lib/resource/ResourceDetail.svelte';

	// Read once: the (app) layout keys the page on its route params (#290).
	const id = page.params.id ?? '';
</script>

<div class="page">
	<PageHeader hideTitle title={m['resource.editTitle']({ resource: quotesResource.label })} />

	<ResourceDetail resource={quotesResource} {id} />
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
		/* Readable form width, as the items pages. */
		max-width: 720px;
	}
</style>
