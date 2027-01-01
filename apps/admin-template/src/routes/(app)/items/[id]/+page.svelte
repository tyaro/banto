<script lang="ts">
	import { page } from '$app/state';
	import { PageHeader } from '@banto/ui';
	import { recordPageTitle } from '#lib/resource/recordPageTitle.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { itemsResource } from '#lib/banto/resources/items.js';
	import ResourceDetail from '#lib/resource/ResourceDetail.svelte';
	// [scaffold:attachments] begin
	import ItemAttachments from '../ItemAttachments.svelte';
	// [scaffold:attachments] end
	// [scaffold:comments] begin
	import ItemComments from '../ItemComments.svelte';
	// [scaffold:comments] end

	// SvelteKit REUSES a page component between two [id] values (Issue #290);
	// the (app) layout keys the page on its route params, so reading the param
	// once is enough here and in ResourceDetail. Do not move this page out from
	// under that layout without re-checking it (e2e smoke scenario 3f).
	const id = page.params.id ?? '';
</script>

<div class="page">
	<PageHeader hideTitle title={recordPageTitle(itemsResource, sessionStore.role)} />

	<ResourceDetail resource={itemsResource} {id}>
		{#snippet after(panel)}
			<!-- [scaffold:attachments] begin -->
			<!-- M20 demo wiring (ItemAttachments.svelte has the details). The retry of a
			     failed upload lists the files in the form itself: one list, not two. -->
			{#if !panel.filesInForm}
				<ItemAttachments id={panel.id} canWrite={panel.canWrite} />
			{/if}
			<!-- [scaffold:attachments] end -->
			<!-- [scaffold:comments] begin -->
			<!-- Record comments (ItemComments.svelte has the details). -->
			<ItemComments id={panel.id} canWrite={panel.canWrite} setUnsaved={panel.setUnsaved} />
			<!-- [scaffold:comments] end -->
		{/snippet}
	</ResourceDetail>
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
