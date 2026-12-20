import { describe, expect, it } from 'vitest';
import {
	dateOfTimestamp,
	describeDates,
	formatDate,
	isValidDate,
	monthName,
	monthShort,
	todayLocal,
	tzOffsetMinutes,
	yearOf
} from './dates';

describe('isValidDate', () => {
	it('accepts real days, including leap days', () => {
		for (const ok of ['2024-02-29', '2000-02-29', '1999-12-31', '2024-01-01']) {
			expect(isValidDate(ok), ok).toBe(true);
		}
	});

	it('rejects everything else', () => {
		for (const bad of [
			'2023-02-29',
			'1900-02-29',
			'2024-13-01',
			'2024-00-10',
			'2024-04-31',
			'2024-2-3',
			'2024-02-03T10:00',
			'',
			'yesterday',
			'0999-01-01'
		]) {
			expect(isValidDate(bad), bad).toBe(false);
		}
	});
});

describe('todayLocal', () => {
	it('uses the local day and pads', () => {
		expect(todayLocal(new Date(2024, 0, 5, 23, 59))).toBe('2024-01-05');
		expect(todayLocal(new Date(2024, 11, 31, 0, 0))).toBe('2024-12-31');
	});

	it('is a valid date', () => {
		expect(isValidDate(todayLocal())).toBe(true);
	});
});

describe('yearOf and months', () => {
	it('reads the year', () => {
		expect(yearOf('2024-03-09')).toBe(2024);
		expect(yearOf('nope')).toBeNull();
		expect(yearOf(null)).toBeNull();
	});

	it('names months', () => {
		expect(monthName(1)).toBe('January');
		expect(monthShort(12)).toBe('Dec');
		expect(monthName(0)).toBe('');
		expect(monthName(13)).toBe('');
	});
});

describe('formatting', () => {
	it('formats a date', () => {
		expect(formatDate('2024-03-09')).toBe('9 Mar 2024');
		expect(formatDate('2024-3-9')).toBe('');
		expect(formatDate(null)).toBe('');
	});

	it('describes the dates of a read', () => {
		expect(describeDates('2024-03-01', '2024-03-20')).toBe('1 Mar 2024 → 20 Mar 2024');
		expect(describeDates('2024-03-01', '2024-03-01')).toBe('1 Mar 2024');
		expect(describeDates(null, '2024-03-20')).toBe('20 Mar 2024');
		expect(describeDates('2024-03-01', null)).toBe('since 1 Mar 2024');
		expect(describeDates(null, null)).toBe('');
	});

	it('takes the local day of a timestamp', () => {
		const noon = new Date(2024, 5, 15, 12, 0, 0).getTime() / 1000;
		expect(dateOfTimestamp(noon)).toBe('2024-06-15');
	});
});

describe('tzOffsetMinutes', () => {
	const zone = (behindUtc: number) => ({ getTimezoneOffset: () => behindUtc });

	it('is minutes east of UTC: the opposite sign of getTimezoneOffset', () => {
		expect(tzOffsetMinutes(zone(-120))).toBe(120); // UTC+2
		expect(tzOffsetMinutes(zone(180))).toBe(-180); // UTC-3
		expect(tzOffsetMinutes(zone(-330))).toBe(330); // India
	});

	it('is a plain 0 in UTC (not -0)', () => {
		expect(Object.is(tzOffsetMinutes(zone(0)), 0)).toBe(true);
		expect(Object.is(tzOffsetMinutes(zone(-0)), 0)).toBe(true);
	});

	it('stays inside the range the API accepts', () => {
		expect(tzOffsetMinutes(zone(-100000))).toBe(840);
		expect(tzOffsetMinutes(zone(100000))).toBe(-840);
		expect(tzOffsetMinutes(zone(Number.NaN))).toBe(0);
	});

	it('works for the real clock', () => {
		const n = tzOffsetMinutes();
		expect(Number.isInteger(n) && n >= -840 && n <= 840).toBe(true);
	});
});
