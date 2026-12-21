import { describe, expect, it } from 'vitest';
import { yearChoices } from './history';

describe('yearChoices', () => {
	it('adds the current year once, newest first', () => {
		expect(yearChoices([2022, 2024], 2026)).toEqual([2026, 2024, 2022]);
		expect(yearChoices([2026, 2024], 2026)).toEqual([2026, 2024]);
		expect(yearChoices([], 2026)).toEqual([2026]);
	});
});
