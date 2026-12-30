// Component tests for the top of the Library (ADR 0036): render on the server side, check the HTML.
import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { WORK_SORTS } from '../library/sort';
import ListHeading from './library/ListHeading.svelte';
import SearchField from './library/SearchField.svelte';
import SortMenu from './library/SortMenu.svelte';

const field = (props: Record<string, unknown> = {}) =>
	render(SearchField, {
		props: {
			value: '',
			count: 0,
			oninput: () => {},
			onclear: () => {},
			onfilter: () => {},
			...props
		}
	}).body;

/** The accessible names of the buttons, in order. */
const buttons = (html: string) =>
	[...html.matchAll(/<button[^>]*aria-label="([^"]*)"/g)].map((m) => m[1]);

describe('SearchField', () => {
	it('has the Filter button inside, named and without a badge when nothing is on', () => {
		const html = field();
		expect(buttons(html)).toEqual(['Filter']);
		expect(html).not.toContain('class="badge');
		expect(html.indexOf('<button')).toBeGreaterThan(html.indexOf('id="search"'));
	});

	it('says how many filters are on, with the ✕ before Filter', () => {
		const html = field({ value: 'raven', count: 2 });
		expect(buttons(html)).toEqual(['Clear search', 'Filter (2)']);
		expect(html).toMatch(/class="badge[^"]*"[^>]*>2</);
	});

	it('has no Filter button where the server cannot filter', () => {
		expect(buttons(field({ onfilter: undefined }))).toEqual([]);
	});
});

const sortButton = (sort: { field: 'title' | 'added'; reversed: boolean }) =>
	render(SortMenu, {
		props: { fields: WORK_SORTS, sort, words: true, onchoose: () => {} }
	}).body;

/** What a person sees: the tags, comments and drawings left out. */
const seen = (html: string) =>
	html
		.replace(/<!--.*?-->/gs, '')
		.replace(/<[^>]*>/g, ' ')
		.replace(/\s+/g, ' ')
		.trim();

describe('the Sort button on the list', () => {
	it('says the order in words, with an arrow only when it is turned around', () => {
		const html = sortButton({ field: 'added', reversed: false });
		expect(seen(html)).toBe('Recently added');
		expect(html).toContain('aria-label="Sort: Recently added, newest first"');
		expect(seen(sortButton({ field: 'title', reversed: true }))).toBe('Title ↓');
	});
});

describe('ListHeading', () => {
	const heading = (filtering: boolean, count: number | null = null) =>
		render(ListHeading, {
			props: {
				filtering,
				count,
				children: createRawSnippet(() => ({ render: () => '<b>sort</b>' }))
			}
		}).body;

	it('calls the whole list "All books" and a narrowed one "Results"', () => {
		expect(seen(heading(false))).toBe('All books sort');
		expect(seen(heading(true))).toBe('Results sort');
	});

	it('says how many there are, once that is known', () => {
		expect(seen(heading(false, 10))).toBe('All books · 10 sort');
		expect(seen(heading(true, 3))).toBe('Results · 3 sort');
	});
});
