<script lang="ts">
	/** A host for Pagination: keeps `page` / `pageSize` as an app would. */
	import { Pagination, type UiMessages } from '../../src/index';

	let {
		page = $bindable(1),
		pageCount,
		hasNext,
		pageSize = $bindable(),
		pageSizeOptions,
		totalCount,
		label,
		messages,
		onPageChange,
		onPageSizeChange
	}: {
		page?: number;
		pageCount?: number;
		hasNext?: boolean;
		pageSize?: number;
		pageSizeOptions?: number[];
		totalCount?: number;
		label?: string;
		messages?: UiMessages;
		onPageChange?: (page: number) => void;
		onPageSizeChange?: (size: number) => void;
	} = $props();
</script>

<Pagination
	{page}
	{pageCount}
	{hasNext}
	{pageSize}
	{pageSizeOptions}
	{totalCount}
	{label}
	{messages}
	onPageChange={(next) => {
		onPageChange?.(next);
		page = next;
	}}
	onPageSizeChange={(size) => {
		onPageSizeChange?.(size);
		pageSize = size;
	}}
/>
