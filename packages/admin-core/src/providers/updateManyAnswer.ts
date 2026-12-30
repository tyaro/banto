/**
 * The check of an `updateMany` answer (Issue #1362), shared by the HTTP and
 * Tauri providers.
 */
import { ProviderError } from '../errors';
import type { UpdateManyResult } from '../provider';

/** An answer that does not say what happened: neither success nor a refusal. */
export function unreadableUpdateMany(): ProviderError {
	return new ProviderError({ kind: 'other', message: 'unreadable answer to updateMany' });
}

function isCount(value: unknown): value is number {
	return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

/**
 * `answer` as `{ updated, unchanged }` for a request of `sent` records, or a
 * thrown `unreadableUpdateMany()`: the request is all or nothing, so the two
 * counts add up to `sent`.
 */
export function updateManyAnswer(answer: unknown, sent: number): UpdateManyResult {
	if (typeof answer !== 'object' || answer === null) throw unreadableUpdateMany();
	const { updated, unchanged } = answer as { updated?: unknown; unchanged?: unknown };
	if (!isCount(updated) || !isCount(unchanged) || updated + unchanged !== sent) {
		throw unreadableUpdateMany();
	}
	return { updated, unchanged };
}
