<script lang="ts">
	/**
	 * Test-only host (beforeFooter.test.ts): a `BantoForm` with or without the
	 * `beforeFooter` snippet (Issue #1360), and a footer child.
	 */
	import BantoForm from '../src/BantoForm.svelte';
	import type { FormStore } from '../src/store.svelte';
	import type { FormSchema } from '../src/types';

	interface Props {
		schema: FormSchema;
		store: FormStore;
		withSlot?: boolean;
		submitting?: boolean;
		onSubmit?: (values: Record<string, unknown>) => void;
	}

	let { schema, store, withSlot = false, submitting = false, onSubmit }: Props = $props();
</script>

{#if withSlot}
	<BantoForm {schema} {store} {submitting} onSubmit={onSubmit ?? (() => {})}>
		{#snippet beforeFooter({ disabled })}
			<div data-testid="extra" data-disabled={String(disabled)}>
				<input aria-label="Line" {disabled} />
			</div>
		{/snippet}
		<button type="button">Delete</button>
	</BantoForm>
{:else}
	<BantoForm {schema} {store} {submitting} onSubmit={onSubmit ?? (() => {})}>
		<button type="button">Delete</button>
	</BantoForm>
{/if}
