// The one grid of books and series (ADR 0034), rendered on the server side.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { SeriesSummary } from '../api/comics';
import type { OrganisedWork } from '../api/organise';
import SeriesCard from './library/SeriesCard.svelte';
import WorkGrid from './WorkGrid.svelte';

const series: SeriesSummary = {
	id: 3,
	name: 'Earthsea',
	work_count: 12,
	matching_count: 12,
	finished_count: 0,
	cover_work_id: 7
};

describe('SeriesCard', () => {
	const card = (more: Record<string, unknown> = {}) =>
		render(SeriesCard, { props: { series, count: '12 books', ...more } }).body;

	it('says the formats of its books in the words of a book card', () => {
		expect(card({ series: { ...series, kinds: ['epub'] } })).toContain('>ebook<');
		expect(card({ series: { ...series, kinds: ['audio', 'epub'] } })).toContain('>both<');
		expect(card({ series: { ...series, kinds: ['comic'] } })).toContain('>comic<');
		expect(card({ series: { ...series, kinds: [] } })).not.toContain('kind-badge');
	});

	it('opens the series page with the filters, and says it is a series', () => {
		const html = card({ carry: '?format=epub' });
		expect(html).toContain('href="/series/3?format=epub"');
		expect(html).toContain('src="/api/v1/works/7/cover?size=thumb"');
		expect(html).toMatch(/visually-hidden[^>]*>Series, <\/span>12 books/);
		expect(html).not.toContain('type="checkbox"');
	});

	it('has a tick box when books can be selected', () => {
		const html = card({ onpick: () => {}, selected: true });
		expect(html).toContain('Select Earthsea');
		expect(html).toMatch(/type="checkbox"[^>]*checked/);
	});
});

describe('WorkGrid with series', () => {
	it('draws the cards in the order of the list; a lone book is a book', () => {
		const work = {
			id: 1,
			title: 'Only one of its series',
			authors: [],
			kinds: ['epub'],
			series: { id: 9, name: 'Lone', index: 1 }
		} as unknown as OrganisedWork;
		const html = render(WorkGrid, {
			props: {
				works: [work],
				entries: [{ series }, { work }],
				total: 2,
				showHidden: false,
				menu: false,
				onchange: () => {},
				onnote: () => {},
				onerror: () => {}
			}
		}).body;
		expect(html.match(/<li/g)).toHaveLength(2);
		expect(html.match(/data-testid="work-card"/g)).toHaveLength(1);
		expect(html).toContain('href="/works/1"');
		expect(html).toContain('Lone #1');
	});
});
