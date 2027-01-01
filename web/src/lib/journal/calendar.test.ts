import { describe, expect, it } from 'vitest';
import { busiestMonth, hasYearCard, level, months } from './calendar';

describe('calendar', () => {
	it('lays out the days of a year by month and weekday', () => {
		const year = months(2024);
		expect(year).toHaveLength(12);
		// 1 January 2024 was a Monday.
		expect(year[0].blank).toBe(1);
		expect(year[1].days).toHaveLength(29);
		expect(year[1].days[28]).toBe('2024-02-29');
	});

	it('has one quiet scale', () => {
		expect([0, 60, 900, 3600, 7200].map(level)).toEqual([0, 1, 2, 3, 4]);
	});

	it('tells the year from December on, and past years always', () => {
		const november = new Date(2026, 10, 30);
		expect(hasYearCard(2025, november)).toBe(true);
		expect(hasYearCard(2026, november)).toBe(false);
		expect(hasYearCard(2026, new Date(2026, 11, 1))).toBe(true);
		expect(hasYearCard(2027, november)).toBe(false);
	});

	it('finds the month with most books', () => {
		expect(busiestMonth([0, 2, 1, 2])).toBe(2);
		expect(busiestMonth([0, 0])).toBeNull();
	});
});
