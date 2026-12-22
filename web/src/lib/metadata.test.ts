import { describe, expect, it } from 'vitest';
import type { WorkDetail } from './api/works';
import {
	buildEdit,
	candidateDetails,
	formFromWork,
	hasChanges,
	isLocked,
	matchResultText,
	namesText,
	providerLabel,
	scoreLevel,
	scorePercent,
	splitNames
} from './metadata';

function work(overrides: Partial<WorkDetail> = {}): WorkDetail {
	return {
		id: 1,
		title: 'Dune',
		subtitle: null,
		description: 'A desert planet.',
		series: { id: 3, name: 'Dune Chronicles', index: 1 },
		language: 'en',
		isbn: '9780441172719',
		asin: null,
		published_year: 1965,
		authors: [
			{ id: 1, name: 'Frank Herbert', role: 'author' },
			{ id: 2, name: 'Scott Brick', role: 'narrator' }
		],
		genres: [],
		tags: [],
		items: [],
		library_ids: [],
		cover_url: null,
		locked_fields: ['title'],
		match_state: 'confirmed',
		can_identify: true,
		hidden: false,
		collections: [],
		created_at: 0,
		updated_at: 0,
		...overrides
	};
}

describe('scores', () => {
	it('shows a percentage and a trust level', () => {
		expect(scorePercent(0.934)).toBe('93%');
		expect(scorePercent(1.4)).toBe('100%');
		expect(scorePercent(-1)).toBe('0%');
		expect(scorePercent(Number.NaN)).toBe('');
		expect(scoreLevel(0.9)).toBe('high');
		expect(scoreLevel(0.85)).toBe('high');
		expect(scoreLevel(0.7)).toBe('medium');
		expect(scoreLevel(0.2)).toBe('low');
	});
});

describe('names', () => {
	it('splits on lines and semicolons but not on commas', () => {
		expect(splitNames('Mary Shelley\n  Percy Shelley ;; \nShelley, Mary')).toEqual([
			'Mary Shelley',
			'Percy Shelley',
			'Shelley, Mary'
		]);
		expect(splitNames('  ')).toEqual([]);
		expect(namesText(['A', 'B'])).toBe('A\nB');
	});
});

describe('providers', () => {
	it('has readable names, and falls back to the id', () => {
		expect(providerLabel('openlibrary')).toBe('Open Library');
		expect(providerLabel('other')).toBe('other');
		expect(candidateDetails({ provider: 'hardcover', published_year: 1965, language: 'en' })).toBe(
			'1965 · Hardcover · en'
		);
		expect(candidateDetails({ provider: 'audnexus', published_year: null })).toBe('Audnexus');
	});
});

describe('formFromWork', () => {
	it('shows the work as text', () => {
		const form = formFromWork(work());
		expect(form).toMatchObject({
			title: 'Dune',
			subtitle: '',
			seriesName: 'Dune Chronicles',
			seriesIndex: '1',
			publishedYear: '1965',
			authors: 'Frank Herbert',
			narrators: 'Scott Brick'
		});
		expect(formFromWork(work({ series: null, published_year: null })).seriesIndex).toBe('');
	});
});

describe('buildEdit', () => {
	it('sends genres and tags only when they changed', () => {
		const w = work({ genres: ['fantasy'], tags: ['Trojan War'] });
		const form = formFromWork(w);
		expect(buildEdit(w, form).edit).toEqual({});
		expect(
			buildEdit(w, { ...form, genres: 'fantasy\nhorror', tags: 'Trojan War\n Greece; old \n' }).edit
		).toEqual({ genres: ['fantasy', 'horror'], tags: ['Trojan War', 'Greece; old'] });
		expect(buildEdit(w, { ...form, genres: '' }).edit).toEqual({ genres: [] });
	});

	it('sends nothing when nothing changed', () => {
		const w = work();
		const built = buildEdit(w, formFromWork(w));
		expect(built.edit).toEqual({});
		expect(built.errors).toEqual([]);
		expect(hasChanges(built.edit)).toBe(false);
	});

	it('sends only the changed fields, trimmed', () => {
		const w = work();
		const form = {
			...formFromWork(w),
			title: '  Dune (1965)  ',
			subtitle: 'Book one',
			language: 'PT-BR'
		};
		expect(buildEdit(w, form).edit).toEqual({
			title: 'Dune (1965)',
			subtitle: 'Book one',
			language: 'pt-br'
		});
	});

	it('clears blank optional fields with null', () => {
		const w = work();
		const form = {
			...formFromWork(w),
			description: ' ',
			isbn: '',
			publishedYear: '',
			seriesName: '',
			seriesIndex: ''
		};
		expect(buildEdit(w, form).edit).toEqual({
			description: null,
			isbn: null,
			published_year: null,
			series: null
		});
	});

	it('builds the series and the credits', () => {
		const w = work();
		const form = {
			...formFromWork(w),
			seriesName: 'Saga',
			seriesIndex: '2.5',
			authors: 'Ann\nBob',
			narrators: ''
		};
		expect(buildEdit(w, form).edit).toEqual({
			series: { name: 'Saga', index: 2.5 },
			authors: ['Ann', 'Bob'],
			narrators: []
		});
		const keepName = { ...formFromWork(w), seriesIndex: '' };
		expect(buildEdit(w, keepName).edit).toEqual({
			series: { name: 'Dune Chronicles', index: null }
		});
	});

	it('reports mistakes instead of sending them', () => {
		const w = work();
		const bad = buildEdit(w, {
			...formFromWork(w),
			title: ' ',
			publishedYear: '19x5',
			seriesIndex: 'two'
		});
		expect(bad.errors).toHaveLength(3);
		expect(bad.edit).toEqual({});
		expect(buildEdit(w, { ...formFromWork(w), seriesName: '', seriesIndex: '3' }).errors).toEqual([
			'Give the series a name, or clear its position.'
		]);
	});

	it('adds the fields to unlock', () => {
		const w = work();
		const built = buildEdit(w, formFromWork(w), ['title', 'cover']);
		expect(built.edit).toEqual({ unlock: ['title', 'cover'] });
		expect(hasChanges(built.edit)).toBe(true);
	});
});

describe('locks and results', () => {
	it('knows what is locked', () => {
		expect(isLocked(work(), 'title')).toBe(true);
		expect(isLocked(work(), 'isbn')).toBe(false);
	});

	it('says what a re-match did', () => {
		expect(matchResultText('applied', 'fake D1')).toBe('Matched: fake D1.');
		expect(matchResultText('needs_review')).toContain('needs review');
		expect(matchResultText('no_providers')).toContain('No metadata provider');
		expect(matchResultText('failed', 'timeout')).toContain('timeout');
	});
});
