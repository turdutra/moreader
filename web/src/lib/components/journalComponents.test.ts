// The Journal's editor and entry, rendered on the server side.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import EntryCard from './journal/EntryCard.svelte';
import ReviewEditor from './journal/ReviewEditor.svelte';

const none = () => {};
const work = { id: 7, title: 'Dune', authors: [] };
const draft = { rating: 6, body: 'half written', base: { rating: 8, body: 'old words' } };

describe('ReviewEditor', () => {
	const props = { title: 'Dune', onsave: none, oncancel: none };

	it('starts from the draft, not from the saved review', () => {
		const html = render(ReviewEditor, {
			props: { ...props, saved: { rating: 8, body: 'old words' }, draft }
		}).body;
		expect(html).toContain('half written');
		expect(html).not.toContain('old words');
	});

	it('shows what the review says now when it changed elsewhere', () => {
		const html = render(ReviewEditor, {
			props: { ...props, draft, elsewhere: { rating: 2, body: 'from the phone' } }
		}).body;
		expect(html).toContain('data-testid="changed-elsewhere"');
		expect(html).toContain('from the phone');
	});

	it('does not warn when the other version says the same', () => {
		const html = render(ReviewEditor, {
			props: { ...props, draft, elsewhere: { rating: 6, body: 'half written' } }
		}).body;
		expect(html).not.toContain('changed-elsewhere');
	});
});

describe('EntryCard', () => {
	const props = {
		id: 'read-1',
		work,
		meta: [],
		review: null,
		hasReview: false,
		clippings: 0,
		onedit: none,
		onsave: none,
		oncancel: none
	};

	it('says there is an unsaved draft where its editor would open', () => {
		expect(render(EntryCard, { props: { ...props, draft } }).body).toContain('unsaved draft');
		// The book's review is on another of its reads.
		const older = render(EntryCard, { props: { ...props, hasReview: true, draft } }).body;
		expect(older).not.toContain('unsaved draft');
	});

	it('does not link a book whose files are gone', () => {
		const html = render(EntryCard, { props: { ...props, work: { ...work, gone: true } } }).body;
		expect(html).not.toContain('href="/works/7"');
		expect(render(EntryCard, { props }).body).toContain('href="/works/7"');
	});
});
