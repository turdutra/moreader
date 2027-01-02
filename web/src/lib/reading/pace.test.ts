import { describe, expect, it } from 'vitest';
import { addSample, duration, pace, setShowTimeLeft, showTimeLeft, timeLeft } from './pace';

function memory() {
	const map = new Map<string, string>();
	return {
		getItem: (k: string) => map.get(k) ?? null,
		setItem: (k: string, v: string) => void map.set(k, v)
	};
}

describe('pace', () => {
	it('says nothing before five pages, then the median of the last fifty of that kind', () => {
		const storage = memory();
		for (const s of [10, 20, 30, 40]) addSample(storage, 'epub', s);
		expect(pace(storage, 'epub')).toBeNull();
		addSample(storage, 'epub', 500);
		expect(pace(storage, 'epub')).toBe(30);
		expect(pace(storage, 'comic')).toBeNull();
		for (let i = 0; i < 50; i++) addSample(storage, 'epub', 60);
		expect(pace(storage, 'epub')).toBe(60);
	});

	it('is on until switched off', () => {
		const storage = memory();
		expect(showTimeLeft(storage)).toBe(true);
		setShowTimeLeft(storage, false);
		expect(showTimeLeft(storage)).toBe(false);
	});

	it('words the time left', () => {
		expect(duration(20)).toBe('1 min');
		expect(duration(80 * 60)).toBe('1 h 20 min');
		expect(duration(190 * 60)).toBe('3 h');
		expect(timeLeft(60, 12, 180)).toBe('12 min left in chapter · 3 h in book');
		expect(timeLeft(60, null, 5)).toBe('5 min left in book');
		expect(timeLeft(60, 0, 0)).toBeNull();
		expect(timeLeft(null, 3, 4)).toBeNull();
	});
});
