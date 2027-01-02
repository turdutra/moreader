import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
	addMark,
	addToMarks,
	chooseSpeed,
	clearMarks,
	loadMarks,
	speedFor,
	type PlayMark
} from './playerStore';

const SPEEDS = [1, 1.5, 2];
const stored = new Map<string, string>();

beforeEach(() => {
	stored.clear();
	vi.stubGlobal('localStorage', {
		getItem: (k: string) => stored.get(k) ?? null,
		setItem: (k: string, v: string) => stored.set(k, v),
		removeItem: (k: string) => stored.delete(k)
	});
});

describe('speed per book', () => {
	it('keeps each book its own, and gives a new one the last chosen', () => {
		expect(speedFor(1, SPEEDS)).toBe(1);
		chooseSpeed(1, 1.5);
		expect(speedFor(2, SPEEDS)).toBe(1.5);
		chooseSpeed(2, 2);
		expect(speedFor(1, SPEEDS)).toBe(1.5);
		expect(speedFor(3, SPEEDS)).toBe(2);
	});

	it('takes the single speed of before as the first "last speed"', () => {
		stored.set('moreader.player.rate', '1.5');
		expect(speedFor(1, SPEEDS)).toBe(1.5);
	});

	it('forgets the oldest books beyond 200', () => {
		chooseSpeed(0, 2);
		for (let id = 1; id <= 200; id += 1) chooseSpeed(id, 1.5);
		expect(speedFor(1, SPEEDS)).toBe(1.5);
		expect(speedFor(0, SPEEDS)).toBe(1.5);
	});

	it('does without storage', () => {
		vi.stubGlobal('localStorage', undefined);
		expect(speedFor(1, SPEEDS)).toBe(1);
		expect(() => chooseSpeed(1, 2)).not.toThrow();
	});
});

describe('"Where I was"', () => {
	const mark = (position_s: number): PlayMark => ({ kind: 'jump', position_s, at: 0, back_s: 0 });

	it('keeps the newest 100, and one of two marks closer than 5 seconds', () => {
		let marks: PlayMark[] = [];
		for (let i = 0; i < 105; i += 1) marks = addToMarks(marks, mark(i * 10));
		expect(marks).toHaveLength(100);
		expect(marks[0].position_s).toBe(1040);
		marks = addToMarks(marks, mark(1043));
		expect(marks).toHaveLength(100);
		expect(marks[0].position_s).toBe(1043);
		expect(marks[1].position_s).toBe(1030);
	});

	it('is per book, and cleared whole', () => {
		addMark(1, mark(10));
		addMark(2, mark(20));
		expect(loadMarks(1)).toEqual([mark(10)]);
		clearMarks();
		expect(loadMarks(1)).toEqual([]);
		expect(loadMarks(2)).toEqual([]);
	});
});
