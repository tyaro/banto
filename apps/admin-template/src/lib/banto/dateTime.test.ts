import { afterEach, describe, expect, it, vi } from 'vitest';
import { formatStoredDateTime, localDayFiltersAsStored, parseStoredTimestamp } from './dateTime';

vi.mock('#lib/banto/displayLanguage.js', () => ({ formatLocale: () => 'en-US' }));

/** Node reads `TZ` again when it is assigned, so each test can pick its zone. */
function useZone(zone: string, januaryOffset: number): void {
	vi.stubEnv('TZ', zone);
	// Fail loudly if the zone did not take: a UTC run would pass by accident.
	expect(new Date(2026, 0, 15).getTimezoneOffset()).toBe(januaryOffset);
}

afterEach(() => {
	vi.unstubAllEnvs();
});

describe('parseStoredTimestamp (#1346)', () => {
	const instant = Date.UTC(2026, 10, 2, 16, 20, 5);

	it.each([
		'2026-11-02 16:20:05',
		'2026-11-02T16:20:05',
		'2026-11-02T16:20:05.000Z',
		'2026-11-02 16:20:05.123456+00',
		'2026-11-03 01:20:05+09:00',
		'2026-11-02 11:20:05-0500'
	])('reads %s as the same instant', (value) => {
		useZone('Asia/Tokyo', -540);
		expect(parseStoredTimestamp(value)?.getTime()).toBe(instant);
	});

	it.each([
		'',
		'-',
		'2026-11-02',
		'2026-02-30 00:00:00',
		'2026-11-02 24:00:00',
		'2026-11-02 16:20:05+24:00',
		'2026-11-02 16:20:05+09:60',
		'yesterday'
	])('refuses %j', (value) => {
		expect(parseStoredTimestamp(value)).toBeNull();
		expect(formatStoredDateTime(value)).toBe(value);
	});

	it('shows local time to the second, in the display language', () => {
		useZone('Asia/Tokyo', -540);
		expect(formatStoredDateTime('2026-11-12 14:20:07')).toMatch(/^Nov 12, 2026, 11:20:07\sPM$/);
	});
});

describe('localDayFiltersAsStored (#1346)', () => {
	const between = (from: string | null, to: string | null) => [
		{ field: 'ts', op: 'between' as const, value: [from, to] }
	];
	const sent = (from: string | null, to: string | null) =>
		localDayFiltersAsStored(between(from, to), 'ts')[0].value;

	it('turns local day boundaries into stored UTC text, keeping the input', () => {
		useZone('Asia/Tokyo', -540);
		const filters = between('2026-11-03', '2026-11-04');
		expect(localDayFiltersAsStored(filters, 'ts')[0].value).toEqual([
			'2026-11-02 15:00:00',
			'2026-11-03 15:00:00'
		]);
		expect(filters[0].value).toEqual(['2026-11-03', '2026-11-04']);
	});

	it('follows daylight saving: the two changing days are 23 and 25 hours', () => {
		useZone('America/New_York', 300);
		expect(sent('2026-03-08', '2026-03-09')).toEqual([
			'2026-03-08 05:00:00',
			'2026-03-09 04:00:00'
		]);
		expect(sent('2026-11-01', '2026-11-02')).toEqual([
			'2026-11-01 04:00:00',
			'2026-11-02 05:00:00'
		]);
	});

	it('leaves open ends, non-day values, other fields and other operators alone', () => {
		useZone('Asia/Tokyo', -540);
		expect(sent(null, '2026-11-04')).toEqual([null, '2026-11-03 15:00:00']);
		expect(sent('2026-11-03 01:00:00', null)).toEqual(['2026-11-03 01:00:00', null]);
		const others = [
			{ field: 'day', op: 'between' as const, value: ['2026-11-03', null] },
			{ field: 'ts', op: 'contains' as const, value: '2026-11-03' }
		];
		expect(localDayFiltersAsStored(others, 'ts')).toEqual(others);
	});
});
