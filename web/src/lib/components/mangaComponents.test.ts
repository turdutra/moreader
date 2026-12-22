// Manga metadata from AniList (ADR 0029): the series description, the credit, and Identify.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { SeriesDetail, SeriesWork } from '../api/comics';
import type { CandidateInfo } from '../api/metadata';
import type { WorkDetail } from '../api/works';
import { identifyTarget, isLongDescription } from '../series';
import CandidateCard from './CandidateCard.svelte';
import IdentifyDialog from './IdentifyDialog.svelte';
import MetadataSearch from './MetadataSearch.svelte';
import SeriesAbout from './SeriesAbout.svelte';
import SourceCredit from './SourceCredit.svelte';

const source = { provider: 'anilist', name: 'AniList', url: 'https://anilist.co/manga/30002' };
const about = (more: Partial<SeriesDetail>) =>
	render(SeriesAbout, { props: { series: { name: 'Berserk', ...more } as SeriesDetail } }).body;

describe('SeriesAbout', () => {
	it('shows the year, the description and where it is from', () => {
		const html = about({ published_year: 1989, description: 'Guts <walks>.', source });
		expect(html).toContain('>1989<');
		expect(html).toContain('Guts &lt;walks>.');
		expect(html).toContain('From AniList');
		expect(html).toContain('href="https://anilist.co/manga/30002"');
		expect(html).toContain('rel="noopener noreferrer"');
		expect(html).not.toContain('<button');
		expect(html).not.toContain('folded');
	});

	it('folds a long description', () => {
		const html = about({ description: 'Guts walks. '.repeat(40) });
		expect(html).toContain('folded');
		expect(html).toContain('aria-expanded="false"');
		expect(html).toContain('Show all');
		expect(isLongDescription('a\nb\nc\nd')).toBe(true);
	});

	it('is empty when the server sends none of it', () => {
		expect(about({})).not.toContain('<p');
	});
});

describe('SourceCredit', () => {
	const credit = (s: typeof source | null | undefined) =>
		render(SourceCredit, { props: { source: s } }).body;

	it('links only to https anilist.co', () => {
		expect(credit(source)).toContain('From AniList');
		for (const s of [
			undefined,
			null,
			{ ...source, url: 'https://example.com/x' },
			{ ...source, url: 'javascript:alert(1)' },
			{ ...source, provider: 'hardcover' }
		]) {
			expect(credit(s)).not.toContain('<a');
		}
	});
});

describe('Identify for comics', () => {
	const work = (kind: string, series: string | null) =>
		({
			id: 1,
			title: 'Berserk v01',
			authors: [],
			items: [{ id: 2, kind }],
			series: series === null ? null : { id: 3, name: series, index: 1 }
		}) as unknown as WorkDetail;
	const dialog = (w: WorkDetail) =>
		render(IdentifyDialog, {
			props: { work: w, admin: false, onchanged: () => {}, onclose: () => {} }
		}).body;

	it('says that the whole series changes', () => {
		const html = dialog(work('comic', 'Berserk'));
		expect(html).toContain('This changes all volumes of the series.');
		expect(html).toContain('Identify “Berserk”');
		expect(dialog(work('comic', null))).not.toContain('all volumes');
		expect(dialog(work('epub', 'Dune'))).not.toContain('all volumes');
	});

	it('has no ISBN field', () => {
		const search = (comic?: boolean) =>
			render(MetadataSearch, { props: { workId: 1, comic, onapplied: () => {} } }).body;
		expect(search(true)).not.toContain('ISBN');
		expect(search()).toContain('ISBN');
	});

	it('shows an AniList candidate', () => {
		const candidate = {
			provider: 'anilist',
			external_id: '30002',
			title: 'Berserk',
			authors: ['Kentaro Miura'],
			narrators: [],
			published_year: 1989,
			score: 0.9
		} as unknown as CandidateInfo;
		const html = render(CandidateCard, { props: { candidate, onuse: () => {} } }).body;
		for (const text of ['Berserk', 'Kentaro Miura', '1989 · AniList']) expect(html).toContain(text);
		expect(html).not.toContain('ISBN');
	});

	it('goes through the first comic volume of a series', () => {
		const volume = (id: number, kinds: string[], missing = false) =>
			({ id, kinds, missing }) as unknown as SeriesWork;
		const works = [volume(1, ['epub']), volume(2, ['comic'], true), volume(3, ['comic'])];
		expect(identifyTarget(works)?.id).toBe(3);
		expect(identifyTarget(works.slice(0, 2))?.id).toBe(2);
		expect(identifyTarget(works.slice(0, 1))).toBeNull();
	});
});
