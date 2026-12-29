// Component tests for ADR 0014: render on the server side, check the HTML.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { OrganisedWork } from '../api/organise';
import FilterBuilder from './FilterBuilder.svelte';
import ConfirmHideDialog from './library/ConfirmHideDialog.svelte';
import WorkCard from './WorkCard.svelte';

const work = (extra: Partial<OrganisedWork> = {}): OrganisedWork =>
	({
		id: 4,
		title: 'Dune',
		authors: [{ id: 1, name: 'Frank Herbert', role: 'author' }],
		kinds: ['epub'],
		missing: false,
		cover_url: null,
		...extra
	}) as OrganisedWork;

describe('WorkCard', () => {
	it('is a plain card without the new options', () => {
		const html = render(WorkCard, { props: { work: work() } }).body;
		expect(html).toContain('Dune');
		expect(html).not.toContain('hidden-badge');
		expect(html).not.toContain('aria-haspopup');
		expect(html).not.toContain('type="checkbox"');
	});

	it('marks a hidden work and dims it', () => {
		const html = render(WorkCard, { props: { work: work({ hidden: true }), menu: true } }).body;
		expect(html).toContain('data-testid="hidden-badge"');
		expect(html).toContain('dim');
	});

	it('has a menu button named after the book', () => {
		const html = render(WorkCard, { props: { work: work(), menu: true } }).body;
		expect(html).toContain('aria-haspopup="menu"');
		expect(html).toContain('aria-label="Actions for Dune"');
	});

	it('has a labelled tick box, outside the link, that shows while selecting', () => {
		const html = render(WorkCard, {
			props: { work: work(), selecting: true, selected: true, onpick: () => {} }
		}).body;
		expect(html.indexOf('type="checkbox"')).toBeGreaterThan(html.indexOf('</a>'));
		expect(html).toContain('always');
		expect(html).toContain('type="checkbox"');
		expect(html).toContain('checked');
		expect(html).toContain('Select Dune');
	});
});

describe('ConfirmHideDialog', () => {
	it('asks with the number of books', () => {
		const html = render(ConfirmHideDialog, {
			props: { count: 37, onconfirm: () => {}, onclose: () => {} }
		}).body;
		expect(html).toContain('Hide 37 books from your library?');
		expect(html).toContain('Show hidden');
	});
});

describe('FilterBuilder', () => {
	it('starts empty with the match choice and an add menu', () => {
		const html = render(FilterBuilder, { props: {} }).body;
		expect(html).toContain('Show books that match');
		expect(html).toContain('No conditions yet');
		expect(html).toContain('Add a condition');
		expect(html).not.toContain('data-testid="condition"');
	});

	it('shows the rows of a filter it is given', () => {
		const html = render(FilterBuilder, {
			props: {
				initial: { any: [{ kind: ['epub', 'pdf'] }, { author: 'Le Guin' }] },
				ageRatings: ['Everyone', 'Teen']
			}
		}).body;
		expect(html.match(/data-testid="condition"/g)).toHaveLength(2);
		expect(html).toContain('value="Le Guin"');
		expect(html).toContain('checked');
	});

	it('falls back to the JSON text for a filter the rows cannot show', () => {
		const html = render(FilterBuilder, {
			props: { initial: { all: [{ any: [{ kind: 'epub' }] }] } }
		}).body;
		expect(html).toContain('Filter (JSON)');
		expect(html).toContain('Show as rows');
		expect(html).toContain('Groups inside groups');
	});
});
