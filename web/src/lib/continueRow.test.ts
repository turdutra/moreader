import { describe, expect, it } from 'vitest';
import type { ContinueEntry } from './api/progress';
import { cardLine, readQuery, sinceOf } from './continueRow';

const entry = (extra: Partial<ContinueEntry>): ContinueEntry => ({
	item_id: 1,
	work_id: 1,
	kind: 'epub',
	title: 'A book',
	authors: [],
	percent: 42.4,
	updated_at: 1_798_900_000,
	hidden: false,
	next: false,
	...extra
});

describe('a card of the Continue row', () => {
	it('says what is done and how far it is', () => {
		expect(cardLine(entry({}))).toBe('Reading · 42%');
		expect(cardLine(entry({ kind: 'comic' }))).toBe('Reading · 42%');
		expect(cardLine(entry({ kind: 'audio', position_s: 3725 }))).toBe('Listening · 42% · 1:02:05');
		expect(cardLine(entry({ kind: 'comic', percent: 0, next: true }))).toBe('Next');
	});

	it('opens the next volume at its beginning, whatever was read of it before that moment', () => {
		expect(readQuery(entry({}))).toBe('');
		const query = readQuery(entry({ next: true }));
		expect(query).toBe('?since=1798900000');
		expect(sinceOf(new URLSearchParams(query).get('since'))).toBe(1_798_900_000);
	});

	it('takes no nonsense for a moment', () => {
		for (const value of [null, '', 'x', '-5', '1.5', 'Infinity']) expect(sinceOf(value)).toBe(0);
	});
});
