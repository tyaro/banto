<script lang="ts">
	/**
	 * M19 report demo (docs/design/report-plan.md §3.5, deletable per
	 * docs/template-scope.md §3): a daily report ("日報") built from the
	 * `items` list, showing `@banto/report` end to end (Markdown template +
	 * data bind + print CSS) against real app data. The report prints totals, so
	 * it reads EVERY row, page by page (`readAllRows`, #1324): a number that
	 * covered only the first rows would pass for the whole on paper. A change of
	 * `items` takes the report away until it is read again (numbers known to be
	 * old must not be printed), and the read it replaces asks for no further page.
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
	 * today's. The same when the data moved during both reads (`changed`).
	 */
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import {
		currentSessionScope,
		getDataProvider,
		isCurrentSessionScope,
		notify,
		onInvalidate
	} from '@banto/admin-core';
	import { ReportView } from '@banto/report';
	import * as m from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { formatLocale } from '#lib/banto/displayLanguage.js';
	import { readAllRows } from '#lib/resource/exportRows.js';
	import type { Item } from '#lib/banto/sampleData.js';
	import { byCategory, categoryCounts, computeStatTiles } from '#lib/banto/dashboard.js';
	import { LOW_STOCK_THRESHOLD } from '#lib/banto/resources/items.js';
	import { ErrorState, LoadingState, PageHeader } from '@banto/ui';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { toLoadError } from '#lib/resource/loadFailure.js';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import dailyTemplateJa from '#lib/banto/reports/daily.md?raw';
	import dailyTemplateEn from '#lib/banto/reports/daily.en.md?raw';

	// The template is prose, so it follows Paraglide's locale: an added language reads its
	// fallback's template. Numbers follow `formatLocale()`, the chosen language (#1358).
	// The language is fixed for a page load (switching reloads).
	const dailyTemplate = getLocale() === 'ja' ? dailyTemplateJa : dailyTemplateEn;

	// Only the latest read goes on: an older one, one of a screen that was left, or
	// one of an earlier session stops after the request it is waiting for.
	let latestRead = 0;
	let left = false;

	const read = new ValueRead(async () => {
		const ticket = ++latestRead;
		const scope = currentSessionScope();
		// One provider for every page of this read.
		const provider = getDataProvider();
		try {
			return await readAllRows<Item>(
				(params) => provider.getList<Item>('items', params),
				{ sort: [], filters: [] },
				{ isActive: () => !left && ticket === latestRead && isCurrentSessionScope(scope) }
			);
		} catch (error) {
			// The toast `createListResource` showed: for the latest read, to the same session.
			if (ticket === latestRead && isCurrentSessionScope(scope)) {
				notify('error', toLoadError(error).message);
			}
			throw error;
		}
	});

	$effect(() => {
		const stopFollowing = onInvalidate('items', () => void read.renew());
		// Untracked: a read looks at the session first, and a session check that only
		// failed for a moment must not tear this down (`left`).
		untrack(() => void read.load());
		return () => {
			left = true;
			stopFollowing();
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

	function reportData(items: Item[]) {
		const stats = computeStatTiles(items);
		const lowStock = items
			.filter((item) => item.stock < LOW_STOCK_THRESHOLD)
			.sort((a, b) => a.stock - b.stock)
			.slice(0, LOW_STOCK_DISPLAY_LIMIT)
			.map((item) => ({ name: item.name, stock: item.stock }));

		return {
			date: todayYmd(),
			totalCount: stats.count,
			stockTotal: stats.stockTotal,
			avgPrice: stats.avgPrice,
			lowStockCount: stats.lowStockCount,
			lowStockThreshold: LOW_STOCK_THRESHOLD,
			categories: mergeCategoryRows(items),
			lowStock
		};
	}
</script>

<div class="page">
	<a class="back-link" href={resolve(`items`)}>{m['items.reportBack']()}</a>

	{#if read.error}
		<!-- The report's own heading is not there: keep the document's h1. -->
		<PageHeader hideTitle title={m['items.report']()} />
		<ResourceLoadFailure error={read.error} onReload={() => void read.load()} />
	{:else if read.value?.kind === 'changed'}
		<PageHeader hideTitle title={m['items.report']()} />
		<ErrorState title={m['resource.loadError']()} description={m['report.dataChanged']()}>
			{#snippet action()}
				<button
					type="button"
					class="banto-btn banto-btn--secondary"
					onclick={() => void read.load()}
				>
					{m['common.reload']()}
				</button>
			{/snippet}
		</ErrorState>
	{:else if read.value?.kind === 'ok'}
		<ReportView
			template={dailyTemplate}
			data={reportData(read.value.rows)}
			locale={formatLocale()}
			title={m['items.report']()}
			messages={{
				print: () => m['report.print'](),
				warningCount: (count) => m['report.warningCount']({ count })
			}}
		/>
	{:else}
		<LoadingState label={m['items.loadingData']()} />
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
