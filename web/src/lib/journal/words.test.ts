import { describe, expect, it } from 'vitest';
import { spotAt, wordHref } from './words';

describe('a word’s place', () => {
	const place = { href: 'c1.xhtml', locations: { cfi: 'epubcfi(/6/4!/4/2)' } };
	const locator = place as unknown as Record<string, never>;

	it('goes to the reader and back', () => {
		const href = wordHref({ item_id: 7, locator });
		expect(href).toMatch(/^\/read\/7\?at=/);
		const spot = spotAt(new URL(href!, 'http://x').searchParams.get('at'));
		expect(spot?.locator).toMatchObject(place);
	});

	it('is none without a book, and rubbish is ignored', () => {
		expect(wordHref({ item_id: null, locator })).toBeNull();
		expect(wordHref({ item_id: 7, locator: null })).toBeNull();
		expect(spotAt('{')).toBeNull();
		expect(spotAt('5')).toBeNull();
		expect(spotAt(null)).toBeNull();
	});
});
