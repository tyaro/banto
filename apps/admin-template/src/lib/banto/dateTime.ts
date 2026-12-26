/**
 * Stored timestamps on screen (Issue #1346). The server keeps them as UTC text,
 * mostly without a zone mark: SQLite `datetime('now')` is `YYYY-MM-DD HH:MM:SS`,
 * PostgreSQL `now()::text` is `YYYY-MM-DD HH:MM:SS.ffffff+00`. `new Date()` reads
 * the first one as LOCAL time, so parse stored values here, not with `new Date()`.
 * A calendar-day column (items' `updatedAt`, a local `YYYY-MM-DD`) is not a
 * timestamp: show it as is.
 */
import type { FilterState } from '@banto/admin-core';
import { formatLocale } from '#lib/banto/displayLanguage.js';

const TIMESTAMP =
	/^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2})(?:\.\d+)?)?(?:Z|([+-])(\d{2})(?::?(\d{2}))?)?$/;
const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

/**
 * The instant of a stored timestamp, to the second (a fraction is dropped); no
 * zone mark = UTC. `null` when it is not one.
 */
export function parseStoredTimestamp(value: string): Date | null {
	const match = TIMESTAMP.exec(value);
	if (!match) return null;
	const [year, month, day, hour, minute, second] = match
		.slice(1, 7)
		.map((part) => Number(part ?? 0));
	const date = new Date(0);
	// Not `Date.UTC()`: it reads the years 0-99 as 1900-1999.
	date.setUTCFullYear(year, month - 1, day);
	date.setUTCHours(hour, minute, second, 0);
	// An impossible value (`02-30`, hour 24) rolls over: refuse it.
	if (
		date.toISOString().slice(0, 19) !==
		`${value.slice(0, 10)}T${pad(hour)}:${pad(minute)}:${pad(second)}`
	)
		return null;
	const offsetHour = Number(match[8] ?? 0);
	const offsetMinute = Number(match[9] ?? 0);
	if (offsetHour > 23 || offsetMinute > 59) return null;
	const offset = (match[7] === '-' ? -1 : 1) * (offsetHour * 60 + offsetMinute);
	return new Date(date.getTime() - offset * 60_000);
}

function pad(part: number): string {
	return String(part).padStart(2, '0');
}

/**
 * A stored timestamp as date and time (to the second) in the display language
 * and the browser's time zone. Anything else comes back unchanged.
 */
export function formatStoredDateTime(value: string): string {
	const date = parseStoredTimestamp(value);
	if (date === null) return value;
	return new Intl.DateTimeFormat(formatLocale(), {
		dateStyle: 'medium',
		timeStyle: 'medium'
	}).format(date);
}

/**
 * The start of a LOCAL day, as the UTC text the server stores. Built from the
 * calendar date (not by adding 24 hours), so daylight-saving days are right.
 * A value that is not a `YYYY-MM-DD` day comes back unchanged.
 */
function localDayStartAsStored(value: string): string {
	const match = DAY.exec(value);
	if (!match) return value;
	const date = new Date(0);
	date.setFullYear(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
	date.setHours(0, 0, 0, 0);
	return date.toISOString().slice(0, 19).replace('T', ' ');
}

/**
 * The filters to SEND for a stored-timestamp column: the grid's day range
 * `[from, to)` (days the user picked, date-time-pickers §5.9) becomes the UTC
 * instants where those local days begin, so the server's text comparison selects
 * the days shown. Returns new filter objects: the grid keeps its days.
 */
export function localDayFiltersAsStored(filters: FilterState[], field: string): FilterState[] {
	return filters.map((filter) => {
		if (filter.field !== field || filter.op !== 'between' || !Array.isArray(filter.value)) {
			return filter;
		}
		const value = filter.value.map((end) =>
			typeof end === 'string' ? localDayStartAsStored(end) : end
		);
		return { ...filter, value };
	});
}
