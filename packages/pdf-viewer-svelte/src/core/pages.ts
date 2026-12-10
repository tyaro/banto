/**
 * Page range arithmetic for the viewer (no IO, no DOM). Pages are 1-based, the
 * way a PDF numbers them. A document that is not open has `count` 0 and no
 * valid page; every function then answers with page 1 and "cannot move".
 */

/** A usable page count: a non-negative integer (anything else counts as 0). */
export function normalizePageCount(count: number): number {
	return Number.isFinite(count) && count > 0 ? Math.floor(count) : 0;
}

/**
 * The page to show for a requested page: inside `1..count`, truncated to an
 * integer. Non-finite requests and an empty document give 1.
 */
export function clampPage(page: number, count: number): number {
	const total = normalizePageCount(count);
	if (total === 0 || !Number.isFinite(page)) return 1;
	return Math.min(total, Math.max(1, Math.trunc(page)));
}

export function canGoPrevious(page: number, count: number): boolean {
	return normalizePageCount(count) > 0 && clampPage(page, count) > 1;
}

export function canGoNext(page: number, count: number): boolean {
	const total = normalizePageCount(count);
	return total > 0 && clampPage(page, count) < total;
}

/** The page before `page`, staying on the first page. */
export function previousPage(page: number, count: number): number {
	return clampPage(clampPage(page, count) - 1, count);
}

/** The page after `page`, staying on the last page. */
export function nextPage(page: number, count: number): number {
	return clampPage(clampPage(page, count) + 1, count);
}
