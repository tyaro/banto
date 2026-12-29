<!-- The quotes list (#1360): `ResourceListPage` draws it from `quotesResource`. -->
<script lang="ts">
	import { quotesResource } from '#lib/banto/resources/quotes.js';
	import ResourceListPage from '#lib/resource/ResourceListPage.svelte';
</script>

<ResourceListPage resource={quotesResource} />
