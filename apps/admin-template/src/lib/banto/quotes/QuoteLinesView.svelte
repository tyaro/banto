<!--
	@component
	The lines of one side of a save conflict, read only (#1360): the `detail`
	of the `lines` extra key.
-->
<script lang="ts">
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import { lineAmount, numberText, rowsOf, totalOf } from './quoteLines';

	let { value }: { value: unknown } = $props();

	const rows = $derived(rowsOf(value));
</script>

<!-- svelte-ignore a11y_no_redundant_roles -->
<table role="table">
	<!-- svelte-ignore a11y_no_redundant_roles -->
	<thead role="rowgroup">
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<tr role="row">
			<th scope="col" role="columnheader">{m['quotes.lineDescription']()}</th>
			<th scope="col" role="columnheader" class="num">{m['quotes.lineQuantity']()}</th>
			<th scope="col" role="columnheader" class="num">{m['quotes.lineUnitPrice']()}</th>
			<th scope="col" role="columnheader" class="num">{m['quotes.lineAmount']()}</th>
		</tr>
	</thead>
	<!-- svelte-ignore a11y_no_redundant_roles -->
	<tbody role="rowgroup">
		{#each rows as line, index (index)}
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<tr role="row">
				<td role="cell">{line.description}</td>
				<td role="cell" class="num">{numberText(line.quantity)}</td>
				<td role="cell" class="num">{numberText(line.unitPrice)}</td>
				<td role="cell" class="num">¥{formatCount(lineAmount(line))}</td>
			</tr>
		{:else}
			<!-- svelte-ignore a11y_no_redundant_roles -->
			<tr role="row">
				<td role="cell" colspan="4">{m['quotes.noLines']()}</td>
			</tr>
		{/each}
	</tbody>
	<!-- svelte-ignore a11y_no_redundant_roles -->
	<tfoot role="rowgroup">
		<!-- svelte-ignore a11y_no_redundant_roles -->
		<tr role="row">
			<th scope="row" role="rowheader" colspan="3">{m['quotes.fieldTotal']()}</th>
			<td role="cell" class="num">¥{formatCount(totalOf(value))}</td>
		</tr>
	</tfoot>
</table>

<style>
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--banto-font-size-sm);
	}

	th,
	td {
		padding: var(--banto-space-1);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		text-align: start;
		vertical-align: top;
		overflow-wrap: anywhere;
	}

	.num {
		text-align: end;
		font-variant-numeric: tabular-nums;
	}
</style>
