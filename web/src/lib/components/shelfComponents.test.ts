// Component tests for ADR 0036: render on the server side, check the HTML.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { CollectionInfo } from '../api/organise';
import { NO_CHOICES } from '../library/facets';
import { emptyFilters, type LibraryFilters } from '../library/filters';
import BookTerms from './BookTerms.svelte';
import FilterDialog from './library/FilterDialog.svelte';

const folder = (id: number, name: string, more: Partial<CollectionInfo> = {}) =>
	({
		id,
		name,
		parent_id: null,
		kind: 'folder',
		ordered: false,
		mine: true,
		...more
	}) as CollectionInfo;

const folders = [
	folder(1, 'Read next'),
	folder(2, 'For the trip'),
	folder(3, 'Favourites'),
	folder(4, 'Zebra'),
	folder(5, 'Attic'),
	folder(6, 'Ravens', { kind: 'smart' }),
	folder(7, 'Bob’s picks', { mine: false })
];

const dialog = (initial: Partial<LibraryFilters> = {}, more: Record<string, unknown> = {}) =>
	render(FilterDialog, {
		props: {
			initial: { ...emptyFilters(), ...initial },
			libraries: [],
			choices: {
				...NO_CHOICES,
				genres: ['war', 'poetry', 'horror', 'drama'].map((slug, i) => ({ slug, count: 9 - i })),
				languages: ['en', 'pt'],
				shelves: { 1: 5, 2: 4, 3: 3, 4: 2, 5: 0 },
				tags: [{ tag: 'Troy', count: 2 }]
			},
			folders,
			ageRatings: [],
			toReview: null,
			ondefault: () => {},
			onclose: () => {},
			...more
		}
	}).body;

/** The groups' names, in order. */
const groups = (html: string) => [...html.matchAll(/<h3[^>]*>([^<]*)<\/h3>/g)].map((m) => m[1]);
/** The names on the pills. */
const pills = (html: string) =>
	[...html.matchAll(/<input type="checkbox"[^>]*\/> <span[^>]*>([^<]*)<\/span>/g)].map((m) => m[1]);

describe('FilterDialog', () => {
	it('is one list of groups in order, saved filters first', () => {
		expect(groups(dialog())).toEqual([
			'Saved filters',
			'Shelves',
			'Status',
			'Format',
			'Genre',
			'Tags',
			'Language'
		]);
		expect(dialog()).toContain('Ravens');
		expect(dialog()).not.toContain('Bob’s picks');
	});

	it('offers three formats and no file format', () => {
		const html = dialog();
		expect(pills(html)).toEqual(expect.arrayContaining(['Ebook', 'Audiobook', 'Comic']));
		expect(html).not.toContain('EPUB');
	});

	it('shows the few shelves and genres of most books, and says how many more there are', () => {
		const names = pills(dialog());
		expect(names.slice(0, 3)).toEqual(['Read next', 'For the trip', 'Favourites']);
		expect(names).not.toContain('Zebra');
		expect(names).not.toContain('Drama');
		expect(dialog()).toContain('aria-label="2 more: Shelves"');
		expect(dialog()).toMatch(/aria-expanded="false"[^>]*aria-label="More: Genre"/);
	});

	it('keeps what is ticked in view, also in a closed group', () => {
		const names = pills(dialog({ shelves: [5], tags: ['Sea'], languages: ['pt'] }));
		expect(names).toContain('Attic');
		expect(names).toContain('Sea');
		expect(names).toContain('Portuguese');
		expect(names).not.toContain('Troy');
		expect(names).not.toContain('English');
	});

	it('says Location, and only with more than one', () => {
		const library = (id: number) => ({ id, name: `L${id}`, work_count: 1, hidden: false });
		expect(groups(dialog({}, { libraries: [library(1)] }))).not.toContain('Location');
		expect(groups(dialog({}, { libraries: [library(1), library(2)] })).at(-1)).toBe('Location');
	});

	it('has no saved filters or conditions when only the default is chosen', () => {
		const html = dialog({}, { defaultOnly: true });
		expect(groups(html)[0]).toBe('Shelves');
		expect(html).not.toContain('More conditions');
		expect(html).toContain('Make default');
	});
});

describe('BookTerms', () => {
	const terms = (more: Record<string, unknown> = {}) =>
		render(BookTerms, {
			props: { genres: ['war', 'poetry'], tags: ['Troy', 'Sea', 'Gods'], ...more }
		}).body;

	it('shows the first three, the rest behind "+2", each a link to the Library', () => {
		const html = terms();
		expect(html).toContain('href="/?genre=war"');
		expect(html).toContain('href="/?tag=Troy"');
		expect(html).not.toContain('Gods');
		expect(html).toContain('+2');
		expect(html).toContain('aria-expanded="false"');
	});

	it('has a pencil only for who may correct them', () => {
		expect(terms()).not.toContain('Edit genres and tags');
		expect(terms({ onedit: () => {} })).toContain('aria-label="Edit genres and tags"');
		expect(render(BookTerms, { props: { genres: [], tags: [] } }).body).not.toContain('<section');
	});
});
