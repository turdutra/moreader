import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { DuplicateGroup } from './api/duplicates';
import { deleteChoices, type LoadedItem } from './bookPage';
import DuplicateCard from './components/DuplicateCard.svelte';
import { columns, twins } from './duplicates';

const item = (id: number, size: number, path: string, more: Record<string, unknown> = {}) => ({
	id,
	library_id: 1,
	library: 'Books',
	kind: 'epub' as const,
	path,
	size,
	duration_s: null,
	pages: null,
	language: 'en',
	missing: false,
	deletable: true,
	same_file: null,
	...more
});

const work = (id: number, title: string, items: ReturnType<typeof item>[]) => ({
	id,
	title,
	subtitle: null,
	authors: ['Madeline Miller'],
	series: null,
	volume_number: null,
	chapter_number: null,
	volume_end: null,
	chapter_end: null,
	published_year: null,
	language: 'en',
	isbn: null,
	asin: null,
	cover_url: null,
	items
});

const pair: DuplicateGroup = {
	reason: 'similar',
	formats_differ: false,
	works: [
		work(1, 'Circe', [item(1, 2048, 'a/Circe.epub')]),
		work(2, 'Circe.', [item(2, 4096, 'b/Circe.epub', { deletable: false })])
	]
};

const card = (group: DuplicateGroup) =>
	render(DuplicateCard, {
		props: { group, busy: false, onmerge: () => {}, ondelete: () => {}, onapart: () => {} }
	}).body;

describe('a group of duplicates', () => {
	it('marks what differs and leaves out what no copy has', () => {
		const [first] = columns(pair);
		const differs = (facts: { label: string; differs: boolean }[]) =>
			facts.filter((f) => f.differs).map((f) => f.label);
		expect(differs(first.facts)).toEqual(['common.title']);
		expect(differs(first.items[0].facts)).toEqual(['web.duplicates.size', 'web.duplicates.path']);
		expect(first.facts.map((f) => f.label)).not.toContain('web.duplicates.isbn');
	});

	it('says the reason, and offers to delete only where the library allows it', () => {
		const html = card(pair);
		expect(html).toContain('Nearly the same title and the same author');
		expect(html).toContain('Merge into one…');
		expect(html).toContain('These are different');
		expect(html.match(/Delete this copy…/g)).toHaveLength(1);
		expect(html).toContain('(differs)');
	});

	it('has no merge for one book with the same file twice, and a button for each copy', () => {
		const same = { same_file: 3 };
		const one = work(1, 'Circe', [
			item(3, 1, 'a.epub', same),
			item(4, 1, 'b.epub', same),
			item(5, 2, 'c.pdf')
		]);
		const html = card({ reason: 'same_file', formats_differ: false, works: [one] });
		expect(html).not.toContain('Merge into one…');
		expect(html.match(/Delete this copy…/g)).toHaveLength(2);
		expect(twins(one)).toEqual([3, 4]);
	});

	it('deletes one copy of one format and nothing else', () => {
		const loaded = [3, 4].map(
			(id) =>
				({
					item: { id, kind: 'epub', deletable: true },
					files: [{ id, path: `${id}.epub`, size: 1, missing: false }],
					error: null,
					progress: null
				}) as unknown as LoadedItem
		);
		expect(deleteChoices(loaded, 4)).toMatchObject([{ itemIds: [4], whole: false }]);
	});
});
