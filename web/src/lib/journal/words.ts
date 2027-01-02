// The Journal's list of words (ADR 0039 slice 7): opening a book at a word's place.
import type { Word } from '../api/words';
import { parseLocator } from '../reader/locator';
import type { Spot } from './clippings';

/** The reader at the place of a word, or null when the book or the place is gone. */
export function wordHref(word: Pick<Word, 'item_id' | 'locator'>): string | null {
	if (typeof word.item_id !== 'number' || !word.locator) return null;
	return `/read/${word.item_id}?at=${encodeURIComponent(JSON.stringify(word.locator))}`;
}

/** `?at=`: the place to show, as a visit (the saved position does not move). */
export function spotAt(value: string | null): Spot | null {
	if (!value || value.length > 20_000) return null;
	let parsed: unknown;
	try {
		parsed = JSON.parse(value);
	} catch {
		return null;
	}
	const locator = parseLocator(parsed as Record<string, unknown>);
	return locator ? { id: '', locator, page: null, rect: null, position: null, span: 0 } : null;
}
