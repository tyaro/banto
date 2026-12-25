<script lang="ts">
	/**
	 * M19 report demo (docs/design/report-plan.md §3.5, deletable per
	 * docs/template-scope.md §3): a daily report ("日報") built from the
	 * `items` list, showing `@banto/report` end to end (Markdown template +
	 * data bind + print CSS) against real app data. Same "load once, whole
	 * dataset" pattern as dashboard/+page.svelte ($effect load/dispose
	 * around createListResource) since the report aggregates the full set,
	 * not a paginated window.
	 *
	 * No visible PageHeader here (unlike every other route) - deliberate: the
	 * report's own `<h1>` (rendered from the template's `# 日報（...）`
	 * heading, inside ReportView's paper preview) is the page's real
	 * heading. A second PageHeader `<h1>` above it would be redundant chrome
	 * competing with the "looks like an actual printed page" preview this
	 * page exists to show off - only a small text-link back to the list
	 * takes PageHeader's place.
	 *
	 * #1326: after a failed read there is no report (nothing to print), only the
	 * failure and a reload - a report of 0 or of older rows would pass for
	 * today's.
	 */
	import { resolve } from '$app/paths';
	import { createListResource } from '@banto/admin-core';
	import { ReportView } from '@banto/report';
	import * as m from '#lib/paraglide/messages.js';
	import { ROW_READ_LIMIT, rowsTruncated } from '#lib/resource/rowLimit.js';
	import type { Item } from '#lib/banto/sampleData.js';
	import { byCategory, categoryCounts, computeStatTiles } from '#lib/banto/dashboard.js';
	import { LOW_STOCK_THRESHOLD } from '#lib/banto/resources/items.js';
	import { LoadingState, PageHeader } from '@banto/ui';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { createReadState } from '#lib/resource/readState.svelte.js';
	import dailyTemplate from '#lib/banto/reports/daily.md?raw';

	const list = createListResource<Item>('items', {
		initialParams: { pagination: { offset: 0, limit: ROW_READ_LIMIT } }
	});

	const read = createReadState(list);

	$effect(() => {
		void list.load();
		return () => {
			read.dispose();
			list.dispose();
		};
	});

	// `LOW_STOCK_THRESHOLD` (resources/items.ts) is the same cutoff the
	// dashboard's tile and the list's `low-stock` view use (#555 (4)). This is
	// a single filter over already-loaded rows, not a new count/sum
	// computation (those still all come from computeStatTiles/byCategory/
	// categoryCounts below).
	// Caps the printed 在庫僅少一覧 table to a reasonable page length - with
	// 1,000 seeded items and a uniform stock draw, ~100 rows would be low
	// stock; `lowStockCount` in the summary paragraph still reports the
	// TRUE total, this only limits how many rows the table lists.
	const LOW_STOCK_DISPLAY_LIMIT = 30;

	interface CategoryRow {
		category: string;
		count: number;
		stock: number;
	}

	/**
	 * Joins dashboard.ts's two existing per-category aggregates
	 * (`byCategory` = stock totals, `categoryCounts` = item counts) into the
	 * single {category, count, stock} row shape the report table needs.
	 * This is a plain join over already-computed values, not a new
	 * aggregation - both source arrays do the actual counting/summing.
	 */
	function mergeCategoryRows(items: Item[]): CategoryRow[] {
		const counts = new Map(categoryCounts(items).map((c) => [c.label, c.value]));
		return byCategory(items).map((c) => ({
			category: c.category,
			stock: c.stock,
			count: counts.get(c.category) ?? 0
		}));
	}

	/** `YYYY-MM-DD`, local time (the report's own "作成日", not an item field - no timezone-drift concern `dashboard.ts`'s date formatting deals with elsewhere). */
	function todayYmd(): string {
		const d = new Date();
		return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
	}

	const reportData = $derived.by(() => {
		const items = list.rows;
		const stats = computeStatTiles(items);
		const lowStock = items
			.filter((item) => item.stock < LOW_STOCK_THRESHOLD)
			.sort((a, b) => a.stock - b.stock)
			.slice(0, LOW_STOCK_DISPLAY_LIMIT)
			.map((item) => ({ name: item.name, stock: item.stock }));

		return {
			date: todayYmd(),
			// #1325: the template prints a note when the read left rows out (every
			// number below then covers the rows read only). Keep both in a copy.
			truncated: rowsTruncated(list.totalCount, items.length),
			allCount: list.totalCount,
			totalCount: stats.count,
			stockTotal: stats.stockTotal,
			avgPrice: stats.avgPrice,
			lowStockCount: stats.lowStockCount,
			lowStockThreshold: LOW_STOCK_THRESHOLD,
			categories: mergeCategoryRows(items),
			lowStock
		};
	});
</script>

<div class="page">
	<a class="back-link" href={resolve(`items`)}>{m['items.reportBack']()}</a>

	{#if read.error}
		<!-- The report's own heading is not there: keep the document's h1. -->
		<PageHeader hideTitle title={m['items.report']()} />
		<ResourceLoadFailure error={read.error} onReload={() => void list.load()} />
	{:else if !read.loaded}
		<LoadingState label={m['items.loadingData']()} />
	{:else}
		<ReportView
			template={dailyTemplate}
			data={reportData}
			title={m['items.report']()}
			messages={{
				print: () => m['report.print'](),
				warningCount: (count) => m['report.warningCount']({ count })
			}}
		/>
	{/if}
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	.back-link {
		align-self: flex-start;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.back-link:hover {
		color: var(--banto-text);
	}

	/* The report's own toolbar (ReportView) already hides itself and the
	   app shell on print (app.css); this small nav link is local to the
	   page and gets the same treatment. */
	@media print {
		.back-link {
			display: none;
		}
	}
</style>
