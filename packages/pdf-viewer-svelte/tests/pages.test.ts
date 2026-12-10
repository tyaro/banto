import { describe, expect, it } from 'vitest';
import {
	canGoNext,
	canGoPrevious,
	clampPage,
	nextPage,
	normalizePageCount,
	previousPage
} from '../src/core/pages';

describe('normalizePageCount', () => {
	it('keeps positive integers and floors fractions', () => {
		expect(normalizePageCount(12)).toBe(12);
		expect(normalizePageCount(3.9)).toBe(3);
	});

	it('treats anything unusable as an empty document', () => {
		for (const bad of [0, -1, Number.NaN, Number.POSITIVE_INFINITY])
			expect(normalizePageCount(bad)).toBe(0);
	});
});

describe('clampPage', () => {
	it('keeps a page inside the document', () => {
		expect(clampPage(1, 5)).toBe(1);
		expect(clampPage(3, 5)).toBe(3);
		expect(clampPage(5, 5)).toBe(5);
	});

	it('pulls a page outside the range back to the nearest end', () => {
		expect(clampPage(0, 5)).toBe(1);
		expect(clampPage(-4, 5)).toBe(1);
		expect(clampPage(6, 5)).toBe(5);
		expect(clampPage(Number.MAX_SAFE_INTEGER, 5)).toBe(5);
	});

	it('truncates fractions and answers 1 for non-finite pages', () => {
		expect(clampPage(2.9, 5)).toBe(2);
		expect(clampPage(Number.NaN, 5)).toBe(1);
		expect(clampPage(Number.POSITIVE_INFINITY, 5)).toBe(1);
	});

	it('answers 1 while no document is open', () => {
		expect(clampPage(4, 0)).toBe(1);
		expect(clampPage(4, Number.NaN)).toBe(1);
	});
});

describe('page turning', () => {
	it('moves one page at a time and stops at both ends', () => {
		expect(nextPage(1, 3)).toBe(2);
		expect(nextPage(3, 3)).toBe(3);
		expect(previousPage(3, 3)).toBe(2);
		expect(previousPage(1, 3)).toBe(1);
	});

	it('starts from the clamped page when the request is out of range', () => {
		expect(nextPage(99, 3)).toBe(3);
		expect(previousPage(99, 3)).toBe(2);
		expect(nextPage(-5, 3)).toBe(2);
	});

	it('reports which directions are open', () => {
		expect(canGoPrevious(1, 3)).toBe(false);
		expect(canGoNext(1, 3)).toBe(true);
		expect(canGoPrevious(2, 3)).toBe(true);
		expect(canGoNext(2, 3)).toBe(true);
		expect(canGoPrevious(3, 3)).toBe(true);
		expect(canGoNext(3, 3)).toBe(false);
	});

	it('cannot move in a single-page or empty document', () => {
		expect(canGoPrevious(1, 1)).toBe(false);
		expect(canGoNext(1, 1)).toBe(false);
		expect(canGoPrevious(1, 0)).toBe(false);
		expect(canGoNext(1, 0)).toBe(false);
		expect(nextPage(1, 0)).toBe(1);
		expect(previousPage(1, 0)).toBe(1);
	});
});
