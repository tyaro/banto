<script lang="ts">
	// Standalone page like /ui-demo/document-tabs; the sample itself is shared
	// with the Wizard card on /ui-demo.
	import { PageHeader, SurfaceCard } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import WizardSample from './WizardSample.svelte';
</script>

<PageHeader title={m['uiDemo.wizard.title']()} description={m['uiDemo.wizard.intro']()} />
<SurfaceCard>
	<WizardSample />
</SurfaceCard>
