<script lang="ts">
	/**
	 * Host for paging.test.ts (#1070): owns `page` / `pageSize` the way an app
	 * does (the grid's `page` is controlled) and records what the grid asked
	 * for. `follow: false` is a host that ignores `onPageChange`.
	 */
	import type { ComponentProps } from 'svelte';
	import BantoGrid from '../src/BantoGrid.svelte';
	import type { GridPageInfo } from '../src/core/paging';

	interface Row {
		id: number;
		name: string;
		category: string;
	}

	interface Props extends ComponentProps<typeof BantoGrid<Row>> {
		initialPage?: number;
		initialPageSize?: number;
		follow?: boolean;
	}

	let { initialPage = 1, initialPageSize = 2, follow = true, ...rest }: Props = $props();

	// svelte-ignore state_referenced_locally
	let page = $state(initialPage);
	// svelte-ignore state_referenced_locally
	let pageSize = $state<number | undefined>(initialPageSize);
	let selected = $state<(string | number)[]>([]);
	const asked: number[] = [];
	const infos: GridPageInfo[] = [];

	export function getPage(): number {
		return page;
	}
	export function setPage(next: number) {
		page = next;
	}
	export function setPageSize(next: number | undefined) {
		pageSize = next;
	}
	let rowsOverride = $state<Row[] | undefined>(undefined);
	/** Replaces the rows; called with `setPageSize` before a tick, both land in one update. */
	export function setRows(next: Row[]) {
		rowsOverride = next;
	}
	/** Every page the grid asked for through `onPageChange`, in order. */
	export function getAsked(): number[] {
		return [...asked];
	}
	export function getInfos(): GridPageInfo[] {
		return [...infos];
	}
	export function getSelected(): (string | number)[] {
		return [...selected];
	}
</script>

<BantoGrid
	{...rest}
	rows={rowsOverride ?? rest.rows}
	{page}
	{pageSize}
	bind:selectedRowIds={selected}
	onPageChange={(next) => {
		asked.push(next);
		if (follow) page = next;
	}}
	onPageInfoChange={(info) => infos.push(info)}
/>
