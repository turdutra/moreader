// The row of suggested books and the dialog of one that is not in the library.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { ExternalBook, SimilarBook } from '../api/similar';
import BookRow from './BookRow.svelte';
import ExternalBookDialog from './ExternalBookDialog.svelte';

const external: ExternalBook = {
	id: 5,
	provider: 'hardcover',
	title: 'Hyperion',
	authors: ['Dan Simmons'],
	published_year: 1989,
	cover_url: '/api/v1/works/1/similar/5/cover',
	url: 'https://hardcover.app/books/hyperion',
	description: 'Seven pilgrims <tell> their tales.'
};
const owned = {
	work: { id: 7, title: 'Dune', authors: [], cover_url: null },
	external: null,
	because: []
} as unknown as SimilarBook;
const away: SimilarBook = {
	work: null,
	external,
	because: [{ work_id: 3, title: 'Foundation' }]
};

const row = (items: SimilarBook[]) =>
	render(BookRow, { props: { id: 'for-you', heading: 'For you', items } }).body;

describe('BookRow', () => {
	it('is not there without books', () => {
		expect(row([])).not.toContain('<section');
	});

	it('links a library book and marks an outside one', () => {
		const html = row([owned, away]);
		expect(html).toContain('href="/works/7"');
		expect(html).toContain('aria-labelledby="for-you"');
		expect(html).toContain(
			'aria-label="Hyperion by Dan Simmons. Not in your library. Because you liked Foundation"'
		);
		expect(html).toContain('src="/api/v1/works/1/similar/5/cover"');
		expect(html.match(/>Not in your library</g)).toHaveLength(1);
	});

	it('takes the same id from two providers', () => {
		const other = {
			...away,
			external: { ...external, provider: 'anilist' as const, title: 'Vagabond' }
		};
		const html = row([away, other]);
		expect(html).toContain('Hyperion');
		expect(html).toContain('Vagabond');
	});
});

describe('ExternalBookDialog', () => {
	const dialog = (book: ExternalBook) =>
		render(ExternalBookDialog, { props: { book, onclose: () => {} } }).body;

	it('shows the book and a link to Hardcover', () => {
		const html = dialog(external);
		for (const text of ['Hyperion', 'Dan Simmons', '1989', 'See on Hardcover']) {
			expect(html).toContain(text);
		}
		expect(html).toContain('href="https://hardcover.app/books/hyperion"');
		expect(html).toContain('target="_blank" rel="noopener noreferrer"');
		expect(html).toContain('Seven pilgrims &lt;tell> their tales.');
		expect(dialog({ ...external, description: null })).not.toContain('class="description');
	});

	const anilist: ExternalBook = {
		...external,
		provider: 'anilist',
		url: 'https://anilist.co/manga/30002'
	};

	it('says AniList for a book from there', () => {
		const html = dialog(anilist);
		expect(html).toContain('See on AniList');
		expect(html).toContain('href="https://anilist.co/manga/30002"');
		expect(html).not.toContain('Hardcover');
	});

	it('links each provider only to its own site', () => {
		for (const book of [
			{ ...anilist, url: external.url },
			{ ...external, url: anilist.url },
			{ ...external, provider: 'other' } as unknown as ExternalBook
		]) {
			expect(dialog(book)).not.toContain('See on');
		}
	});

	it('takes a book without a provider, from an older server, for Hardcover', () => {
		const older = { ...external, provider: undefined } as unknown as ExternalBook;
		expect(dialog(older)).toContain('See on Hardcover');
	});

	it('has no link and no picture for other addresses', () => {
		const html = dialog({
			...external,
			url: 'https://example.com/x',
			cover_url: 'https://example.com/x.jpg'
		});
		expect(html).not.toContain('See on Hardcover');
		expect(html).not.toContain('example.com');
	});
});
