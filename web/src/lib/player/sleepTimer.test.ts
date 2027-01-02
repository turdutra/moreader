import { describe, expect, it } from 'vitest';
import { sleepDue, sleepLabel, sleepRemainingMs, sleepVolume, startSleep } from './sleepTimer';

describe('minutes timer', () => {
	const timer = startSleep({ kind: 'minutes', minutes: 15 }, 1_000_000, null);
	it('is due after the minutes, not before', () => {
		expect(timer).toEqual({ kind: 'minutes', endsAtMs: 1_000_000 + 15 * 60_000 });
		expect(sleepDue(timer, 1_000_000 + 15 * 60_000 - 1, 0)).toBe(false);
		expect(sleepDue(timer, 1_000_000 + 15 * 60_000, 0)).toBe(true);
	});
	it('does not care where the playback is', () => {
		expect(sleepDue(timer, 1_000_000 + 1000, 99_999)).toBe(false);
	});
	it('reports the time left and a label', () => {
		expect(sleepRemainingMs(timer, 1_000_000 + 14 * 60_000)).toBe(60_000);
		expect(sleepRemainingMs(timer, 1_000_000 + 99 * 60_000)).toBe(0);
		expect(sleepLabel(timer, 1_000_000 + 14 * 60_000 + 55_000)).toBe('0:05');
		expect(sleepLabel(timer, 1_000_000)).toBe('15:00');
	});
	it('refuses nonsense', () => {
		expect(startSleep({ kind: 'minutes', minutes: 0 }, 0, null)).toBeNull();
	});
});

describe('end of chapter timer', () => {
	const timer = startSleep({ kind: 'chapter' }, 5, 600);
	it('needs to know where the chapter ends', () => {
		expect(timer).toEqual({ kind: 'chapter', endPosition: 600 });
		expect(startSleep({ kind: 'chapter' }, 5, null)).toBeNull();
	});
	it('is due at the end of the chapter, with a little slack', () => {
		expect(sleepDue(timer, 5, 590)).toBe(false);
		expect(sleepDue(timer, 5, 599.7)).toBe(true);
		expect(sleepDue(timer, 5, 600)).toBe(true);
	});
	it('does not run out by itself', () => {
		expect(sleepDue(timer, 9_999_999_999, 10)).toBe(false);
		expect(sleepRemainingMs(timer, 5)).toBeNull();
		expect(sleepLabel(timer, 5)).toBe('End of chapter');
	});
});

describe('the fade', () => {
	it('falls over the last 15 seconds', () => {
		const timer = startSleep({ kind: 'minutes', minutes: 1 }, 0, null);
		expect(sleepVolume(timer, 45_000, 0, 1)).toBe(1);
		expect(sleepVolume(timer, 52_500, 0, 1)).toBe(0.5);
		expect(sleepVolume(timer, 60_000, 0, 1)).toBe(0);
		expect(sleepVolume(null, 0, 0, 1)).toBe(1);
	});
	it('counts the end of a chapter in listening time', () => {
		const timer = startSleep({ kind: 'chapter' }, 0, 600);
		expect(sleepVolume(timer, 0, 585, 1)).toBe(1);
		expect(sleepVolume(timer, 0, 585, 2)).toBe(0.5);
	});
});

describe('no timer', () => {
	it('is never due', () => {
		expect(sleepDue(null, 1, 1)).toBe(false);
		expect(sleepRemainingMs(null, 1)).toBeNull();
		expect(sleepLabel(null, 1)).toBe('Sleep timer');
	});
});
