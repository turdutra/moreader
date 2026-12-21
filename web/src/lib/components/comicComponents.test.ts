// Component tests for the comic and series pieces: render on the server side, check the HTML.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { SeriesWork } from '../api/comics';
import Chips from './Chips.svelte';
import ComicReader from './ComicReader.svelte';
import KindBadge from './KindBadge.svelte';
import LibraryTabs from './LibraryTabs.svelte';
import ReadingDirection from './ReadingDirection.svelte';
import SeriesWorkRow from './SeriesWorkRow.svelte';

describe('KindBadge for the new formats', () => {
	it('says comic for a comic-only work', () => {
		const html = render(KindBadge, { props: { kinds: ['comic'] as never } }).body;
		expect(html).toContain('>comic<');
	});

	it('keeps MOBI and FB2 under ebook, and a mix of comic and book too', () => {
		expect(render(KindBadge, { props: { kinds: ['mobi', 'fb2'] as never } }).body).toContain(
			'>ebook<'
		);
		expect(render(KindBadge, { props: { kinds: ['comic', 'epub'] as never } }).body).toContain(
			'>ebook<'
		);
		expect(render(KindBadge, { props: { kinds: ['comic', 'audio'] as never } }).body).toContain(
			'>both<'
		);
	});
});

describe('Chips', () => {
	it('lists the labels as text', () => {
		const html = render(Chips, { props: { items: ['Action', '<b>x</b>'], label: 'Genres' } }).body;
		expect(html).toContain('aria-label="Genres"');
		expect(html).toContain('>Action<');
		expect(html).not.toContain('<b>x</b>');
	});

	it('renders nothing without items', () => {
		expect(render(Chips, { props: { items: [], label: 'Tags' } }).body).not.toContain('<ul');
	});
});

describe('LibraryTabs', () => {
	const hrefs = { books: '/?q=one', series: '/?view=series&kind=audio', folders: '/?view=folders' };

	it('marks the open view and links each one with what it had last', () => {
		const html = render(LibraryTabs, { props: { active: 'series', hrefs } }).body;
		expect(html).toContain('href="/?q=one"');
		expect(html).toContain('href="/?view=folders"');
		expect(html).toMatch(/href="\/\?view=series&amp;kind=audio" aria-current="page"/);
	});

	it('leaves Folders out on a server without them', () => {
		const html = render(LibraryTabs, { props: { active: 'books', hrefs, folders: false } }).body;
		expect(html).not.toContain('view=folders');
	});
});

describe('ReadingDirection', () => {
	it('shows text to a reader and buttons to an admin', () => {
		const text = render(ReadingDirection, {
			props: { workId: 1, value: 'rtl', canEdit: false, onchanged: () => {} }
		}).body;
		expect(text).toContain('Right to left');
		expect(text).not.toContain('<button');

		const admin = render(ReadingDirection, {
			props: { workId: 1, value: 'rtl', canEdit: true, onchanged: () => {} }
		}).body;
		expect(admin.match(/<button/g)).toHaveLength(3);
		expect(admin).toMatch(/aria-pressed="true"[^>]*>\s*Right to left/);
	});

	it('assumes left to right when the server says nothing', () => {
		const html = render(ReadingDirection, {
			props: { workId: 1, value: undefined, canEdit: true, onchanged: () => {} }
		}).body;
		expect(html).toMatch(/aria-pressed="true"[^>]*>\s*Left to right/);
	});
});

describe('SeriesWorkRow', () => {
	const row = (work: Partial<SeriesWork> & Pick<SeriesWork, 'id' | 'title'>) =>
		render(SeriesWorkRow, {
			props: {
				work: { kinds: ['comic'], missing: false, hidden: false, ...work },
				busy: false,
				onfinish: () => {}
			}
		}).body;

	it('shows the volume, the progress and Continue for a work in progress', () => {
		const html = row({
			id: 3,
			title: 'The Golden Age',
			volume_number: 3,
			item_id: 30,
			progress_percent: 40,
			my_read_status: 'reading'
		});
		expect(html).toContain('Vol. 3');
		expect(html).toContain('40%');
		expect(html).toContain('href="/read/30"');
		expect(html).toContain('>Continue<');
		expect(html).toContain('Mark finished');
	});

	it('shows a finished work as such, without the mark button', () => {
		const html = row({
			id: 1,
			title: 'One',
			volume_number: 1,
			item_id: 10,
			my_read_status: 'finished'
		});
		expect(html).toContain('Finished');
		expect(html).toContain('Read again');
		expect(html).not.toContain('Mark finished');
	});

	it('has no Read link for a missing file, and calls a work without numbers a special', () => {
		const html = row({ id: 2, title: 'Extra', item_id: 20, missing: true });
		expect(html).not.toContain('href="/read/');
		expect(html).toContain('Special');
		expect(html).toContain('missing');
	});
});

describe('ComicReader', () => {
	it('starts by saying it is opening, with a back link and labelled controls', () => {
		const html = render(ComicReader, {
			props: {
				itemId: 5,
				title: 'Berserk 1',
				backHref: '/works/9',
				initial: null,
				workId: 9,
				seriesId: 2,
				direction: 'rtl'
			}
		}).body;
		expect(html).toContain('Opening the comic');
		expect(html).toContain('aria-label="Back to the book"');
		expect(html).toContain('Berserk 1');
		expect(html).toContain('aria-label="Next page"');
		expect(html).toContain('aria-label="Previous page"');
		expect(html).toContain('aria-label="Page"');
		expect(html).toContain('data-direction="rtl"');
	});
});
