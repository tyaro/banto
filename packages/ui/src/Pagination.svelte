<script lang="ts">
	/**
	 * Pagination (#1070): previous / next buttons, the page indicator ("1 / 3"),
	 * and optionally a page-size select and the total. Made for touch panels
	 * and monitoring screens, so there is no list of page numbers.
	 *
	 * - Controlled: the host owns `page` (1-based) and `pageCount`, slices its
	 *   rows itself and answers `onPageChange(page)`. Nothing is kept here.
	 * - Without the total (`pageCount` omitted, e.g. a history read by cursor
	 *   that never counts its rows): the indicator is "2 ページ"
	 *   (`messages.paginationPageUnknown`), `page` is only floored at 1, "next"
	 *   is enabled exactly when the host says `hasNext`, "previous" when
	 *   `page > 1`. The focus hand-over and the announcement work the same.
	 * - `pageCount` 0 (no rows) shows "0 / 0" with both buttons disabled. A
	 *   `page` outside 1..pageCount is shown clamped; the host is not called.
	 * - The page-size select is drawn only when BOTH `pageSize` and
	 *   `pageSizeOptions` are given. A `pageSize` missing from the options is
	 *   added to them. `onPageSizeChange(size)` only reports the choice: which
	 *   page to show next (usually 1) is the host's call.
	 * - The buttons are plain `<button>`s (Tab, Enter / Space; no shortcut of
	 *   their own) with the theme's `.banto-btn` look, so their height follows
	 *   the density (`--banto-control-height`: 48px in touch). They are
	 *   `disabled` at the ends; when the button that has the focus becomes
	 *   disabled, the focus moves to the other one instead of being dropped.
	 * - A change of `page` after the mount is read out through a polite live
	 *   region (`messages.paginationPageChanged`); the first render is silent.
	 * - Text comes from `messages` (docs/conventions.md §13); the number
	 *   formatting is the message functions' own.
	 */
	import { tick } from 'svelte';
	import ChevronLeft from './icons/ChevronLeft.svelte';
	import ChevronRight from './icons/ChevronRight.svelte';
	import { defaultUiMessages, type UiMessages } from './messages';

	interface Props {
		/** The current page, 1-based. */
		page: number;
		/**
		 * How many pages there are; 0 when there is nothing to page through.
		 * Leave it out when the total is unknown (then `hasNext` decides "next").
		 */
		pageCount?: number;
		/**
		 * Only without `pageCount`: whether a page after this one exists
		 * ("next" is enabled only when this is `true`). Ignored when `pageCount` is given.
		 */
		hasNext?: boolean;
		/** Called with the page the user asked for (within 1..pageCount; 1 or more without it). */
		onPageChange: (page: number) => void;
		/** Rows per page. The select needs `pageSizeOptions` too. */
		pageSize?: number;
		/** The page sizes to choose from, e.g. `[20, 50, 100]`. */
		pageSizeOptions?: readonly number[];
		/** Called with the page size the user picked. */
		onPageSizeChange?: (size: number) => void;
		/** Total number of rows; shown ("全 N 件") when given. */
		totalCount?: number;
		/** Accessible name of the `<nav>`. Default `messages.paginationLabel()`. */
		label?: string;
		/** Text overrides (i18n layer 1). */
		messages?: UiMessages;
		class?: string;
	}

	let {
		page,
		pageCount,
		hasNext,
		onPageChange,
		pageSize,
		pageSizeOptions,
		onPageSizeChange,
		totalCount,
		label,
		messages,
		class: className
	}: Props = $props();

	const uid = $props.id();
	const t = $derived({ ...defaultUiMessages, ...messages });

	const known = $derived(pageCount !== undefined);
	const count = $derived(
		pageCount !== undefined && Number.isFinite(pageCount) ? Math.max(0, Math.floor(pageCount)) : 0
	);
	const floored = $derived(Math.max(1, Number.isFinite(page) ? Math.floor(page) : 1));
	const current = $derived(known ? (count === 0 ? 0 : Math.min(count, floored)) : floored);
	const canPrev = $derived(current > 1);
	const canNext = $derived(known ? current < count : hasNext === true);

	const sizes = $derived.by(() => {
		if (pageSize === undefined || pageSizeOptions === undefined) return undefined;
		return [...new Set([...pageSizeOptions, pageSize])].sort((a, b) => a - b);
	});

	let prevEl = $state<HTMLButtonElement>();
	let nextEl = $state<HTMLButtonElement>();

	// Text of the live region: empty until `page` changes, so nothing is read on mount.
	let announcement = $state('');
	let announced: number | undefined;
	$effect(() => {
		const now = current;
		const text = known ? t.paginationPageChanged(now, count) : t.paginationPageChangedUnknown(now);
		if (announced !== undefined && announced !== now) announcement = text;
		announced = now;
	});

	// A disabled button cannot keep the focus: hand it to the other button.
	// Looked at before the DOM update, while the button about to be disabled
	// still has the focus.
	$effect.pre(() => {
		// Read first, so the effect depends on both whatever has the focus now.
		const [prevOn, nextOn] = [canPrev, canNext];
		const active = typeof document === 'undefined' ? null : document.activeElement;
		let target: 'prev' | 'next' | undefined;
		if (active && active === prevEl && !prevOn && nextOn) target = 'next';
		else if (active && active === nextEl && !nextOn && prevOn) target = 'prev';
		if (!target) return;
		const to = target;
		void tick().then(() => (to === 'next' ? nextEl : prevEl)?.focus());
	});

	function handleSizeChange(event: Event & { currentTarget: HTMLSelectElement }) {
		const size = Number(event.currentTarget.value);
		// Controlled: the select shows the host's `pageSize` until the host changes it.
		if (pageSize !== undefined) event.currentTarget.value = String(pageSize);
		if (Number.isFinite(size) && size !== pageSize) onPageSizeChange?.(size);
	}
</script>

<nav class={['banto-pagination', className]} aria-label={label ?? t.paginationLabel()}>
	{#if totalCount !== undefined}
		<span class="total">{t.paginationTotal(totalCount)}</span>
	{/if}
	{#if sizes && pageSize !== undefined}
		<span class="size">
			<label for="{uid}-size">{t.paginationPageSize()}</label>
			<select id="{uid}-size" value={String(pageSize)} onchange={handleSizeChange}>
				{#each sizes as size (size)}
					<option value={String(size)}>{t.paginationPageSizeOption(size)}</option>
				{/each}
			</select>
		</span>
	{/if}
	<span class="pager">
		<button
			bind:this={prevEl}
			type="button"
			class="banto-btn banto-btn--secondary"
			data-pagination="prev"
			disabled={!canPrev}
			onclick={() => onPageChange(current - 1)}
		>
			<span class="icon" aria-hidden="true"><ChevronLeft size={16} /></span>
			{t.paginationPrev()}
		</button>
		<span class="page" data-pagination="page">
			{known ? t.paginationPage(current, count) : t.paginationPageUnknown(current)}
		</span>
		<button
			bind:this={nextEl}
			type="button"
			class="banto-btn banto-btn--secondary"
			data-pagination="next"
			disabled={!canNext}
			onclick={() => onPageChange(current + 1)}
		>
			{t.paginationNext()}
			<span class="icon" aria-hidden="true"><ChevronRight size={16} /></span>
		</button>
	</span>
	<span class="visually-hidden" role="status" aria-live="polite">{announcement}</span>
</nav>

<style>
	/* Everything wraps: at 320px or with 200% text the parts stack instead of clipping. */
	.banto-pagination {
		position: relative;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: var(--banto-space-2) var(--banto-space-4);
		min-width: 0;
		color: var(--banto-text);
		font-size: var(--banto-font-size-sm);
	}

	.total {
		color: var(--banto-text-muted);
	}

	.size,
	.pager {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-2);
		min-width: 0;
	}

	.page {
		/* Room for "12 / 34" without the buttons moving on every page. */
		min-width: 4.5em;
		text-align: center;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	.pager > button {
		/* At least a square target, whatever the label's length. */
		min-width: var(--banto-control-height);
	}

	.icon {
		display: inline-flex;
	}

	.banto-pagination:dir(rtl) .icon {
		transform: scaleX(-1);
	}

	select {
		box-sizing: border-box;
		max-width: 100%;
		min-height: var(--banto-control-height);
		padding: 0 var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-md);
		background: var(--banto-surface);
		color: var(--banto-text);
		font: inherit;
	}

	select option {
		background-color: var(--banto-surface-overlay);
		color: var(--banto-text);
	}

	select:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: calc(-1 * var(--banto-border-width-strong));
		box-shadow: var(--banto-focus-ring);
	}

	.visually-hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}
</style>
