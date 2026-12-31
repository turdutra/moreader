import { describe, expect, it } from 'vitest';
import { ReturnPoint } from './returnPoint.svelte';

describe('the way back after a jump', () => {
	it('is the place jumped from, and is used up by going back', () => {
		const back = new ReturnPoint<string>();
		expect(back.take()).toBeNull();
		back.jumped('A');
		expect(back.fresh).toBe(true);
		expect(back.take()).toBe('A');
		expect(back.place).toBeNull();
		expect(back.fresh).toBe(false);
	});

	it('stays after pages were turned', () => {
		const back = new ReturnPoint<string>();
		back.jumped('A');
		back.turned();
		back.turned();
		expect(back.fresh).toBe(false);
		expect(back.place).toBe('A');
	});

	it('is the first place when jumping again without reading', () => {
		const back = new ReturnPoint<string>();
		back.jumped('A');
		back.jumped('B');
		expect(back.place).toBe('A');
	});

	it('is the last place that was read', () => {
		const back = new ReturnPoint<string>();
		back.jumped('A');
		back.turned();
		back.jumped('B');
		expect(back.place).toBe('B');
		expect(back.fresh).toBe(true);
	});
});
