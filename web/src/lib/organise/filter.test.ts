import { describe, expect, it } from 'vitest';
import {
	describeCondition,
	emptyModel,
	filterParam,
	locateIssue,
	modelFromParam,
	newCondition,
	parseFilter,
	parseFilterText,
	toJson,
	validateModel,
	type Condition,
	type FilterModel
} from './filter';

const model = (match: 'all' | 'any', ...conditions: Condition[]): FilterModel => ({
	match,
	conditions
});

/** model -> JSON -> text -> model comes back the same. */
function roundTrip(m: FilterModel): FilterModel | null {
	return parseFilterText(JSON.stringify(toJson(m))).model;
}

describe('writing the server JSON', () => {
	it('has no filter without conditions', () => {
		expect(toJson(emptyModel())).toBeNull();
		expect(filterParam(emptyModel())).toBeNull();
	});

	it('writes one key per condition, in a group', () => {
		const json = toJson(
			model(
				'all',
				{ field: 'kind', values: ['epub'] },
				{ field: 'author', value: '  Ursula K. Le Guin ' },
				{ field: 'read_status', values: ['unread', 'want'] },
				{ field: 'rating', mode: 'range', min: 8, max: null },
				{ field: 'finished_on', from: '2026-01-01', to: '' },
				{ field: 'has_progress', value: false },
				{ field: 'in_collection', id: 7 },
				{ field: 'age_rating', mode: 'max', value: 'Teen' }
			)
		);
		expect(json).toEqual({
			all: [
				{ kind: 'epub' },
				{ author: 'Ursula K. Le Guin' },
				{ read_status: ['unread', 'want'] },
				{ rating: { min: 8 } },
				{ finished_on: { from: '2026-01-01' } },
				{ has_progress: false },
				{ in_collection: 7 },
				{ age_rating: { max: 'Teen' } }
			]
		});
	});

	it('writes any, a list of kinds, and the special values', () => {
		expect(
			toJson(
				model(
					'any',
					{ field: 'kind', values: ['epub', 'pdf'] },
					{ field: 'age_rating', mode: 'unrated', value: 'ignored' },
					{ field: 'age_rating', mode: 'exact', value: 'Teen' },
					{ field: 'rating', mode: 'none', min: 3, max: 4 }
				)
			)
		).toEqual({
			any: [
				{ kind: ['epub', 'pdf'] },
				{ age_rating: 'unrated' },
				{ age_rating: 'Teen' },
				{ rating: 'none' }
			]
		});
	});
});

describe('round trip', () => {
	const cases: FilterModel[] = [
		model('all', { field: 'kind', values: ['epub', 'audio'] }),
		model('any', { field: 'library_id', values: [1, 4] }, { field: 'tag', value: 'wizards' }),
		model(
			'all',
			{ field: 'age_rating', mode: 'unrated', value: '' },
			{ field: 'age_rating', mode: 'max', value: 'Mature 17+' },
			{ field: 'age_rating', mode: 'exact', value: 'Teen' }
		),
		model(
			'all',
			{ field: 'rating', mode: 'range', min: 2, max: 9 },
			{ field: 'rating', mode: 'none', min: null, max: null },
			{ field: 'added_at', from: '2025-02-01', to: '2025-02-28' },
			{ field: 'finished_on', from: '', to: '2026-12-31' }
		),
		model('all', { field: 'has_progress', value: true }, { field: 'in_collection', id: 12 }),
		model('all', { field: 'text', value: 'left hand of darkness' })
	];
	for (const [i, c] of cases.entries()) {
		it(`case ${i + 1}`, () => expect(roundTrip(c)).toEqual(c));
	}

	it('reads a bare condition as an all of one', () => {
		expect(parseFilter({ kind: 'epub' }).model).toEqual(
			model('all', { field: 'kind', values: ['epub'] })
		);
	});

	it('survives the URL parameter', () => {
		const m = model('any', { field: 'genre', value: 'fantasy & magic' });
		const param = filterParam(m);
		expect(param).toBe('{"any":[{"genre":"fantasy & magic"}]}');
		expect(modelFromParam(param)).toEqual(m);
	});
});

describe('filters the rows cannot show', () => {
	it('refuses groups inside groups and says why', () => {
		const result = parseFilter({ all: [{ any: [{ kind: 'epub' }] }] });
		expect(result.model).toBeNull();
		expect(result.reason).toMatch(/groups inside groups/i);
	});

	it('refuses ids where the builder has names', () => {
		expect(parseFilter({ all: [{ author: 12 }] }).model).toBeNull();
		expect(parseFilter({ all: [{ series: 3 }] }).reason).toMatch(/series/);
	});

	it('refuses unknown fields, odd shapes and bad JSON', () => {
		expect(parseFilter({ all: [{ colour: 'red' }] }).reason).toMatch(/Unknown field/);
		expect(parseFilter({ all: [{ kind: 'epub', tag: 'x' }] }).model).toBeNull();
		expect(parseFilter({ all: 'epub' }).model).toBeNull();
		expect(parseFilter([]).model).toBeNull();
		expect(parseFilterText('{nope').reason).toMatch(/not valid JSON/);
		expect(modelFromParam('not json')).toBeNull();
		expect(modelFromParam(null)).toBeNull();
	});
});

describe('checks before a request', () => {
	const issue = (c: Condition) => validateModel(model('all', c))[0]?.message ?? null;

	it('wants at least one value in a pick list', () => {
		expect(issue(newCondition('kind'))).toBe('Pick at least one format.');
		expect(issue(newCondition('library_id'))).toBe('Pick at least one library.');
		expect(issue(newCondition('read_status'))).toBe('Pick at least one status.');
		expect(issue({ field: 'kind', values: ['epub'] })).toBeNull();
	});

	it('wants text, within the limit', () => {
		expect(issue(newCondition('author'))).toBe('Type something to look for.');
		expect(issue({ field: 'tag', value: '   ' })).toBe('Type something to look for.');
		expect(issue({ field: 'tag', value: 'x'.repeat(201) })).toBe('At most 200 characters.');
		expect(issue({ field: 'tag', value: 'x'.repeat(200) })).toBeNull();
	});

	it('checks ratings', () => {
		expect(issue(newCondition('rating'))).toBe('Pick a lowest or a highest rating.');
		expect(issue({ field: 'rating', mode: 'range', min: 9, max: 4 })).toBe(
			'The lowest rating is above the highest.'
		);
		expect(issue({ field: 'rating', mode: 'range', min: 0, max: 4 })).toBe(
			'A rating is 0.5 to 5 stars.'
		);
		expect(issue({ field: 'rating', mode: 'range', min: 3, max: 3 })).toBeNull();
		expect(issue({ field: 'rating', mode: 'none', min: null, max: null })).toBeNull();
	});

	it('checks dates', () => {
		expect(issue(newCondition('added_at'))).toBe('Pick a start or an end date.');
		expect(issue({ field: 'added_at', from: '2026-02-30', to: '' })).toBe(
			'Dates look like 2026-01-31.'
		);
		expect(issue({ field: 'finished_on', from: '2026-03-01', to: '2026-02-01' })).toBe(
			'The start date is after the end.'
		);
		expect(issue({ field: 'finished_on', from: '2026-01-01', to: '2026-01-01' })).toBeNull();
	});

	it('checks age rating and folder', () => {
		expect(issue(newCondition('age_rating'))).toBe('Pick an age rating.');
		expect(issue({ field: 'age_rating', mode: 'unrated', value: '' })).toBeNull();
		expect(issue(newCondition('in_collection'))).toBe('Pick a folder.');
	});

	it('names the condition each problem belongs to', () => {
		const issues = validateModel(
			model(
				'all',
				{ field: 'kind', values: ['epub'] },
				newCondition('tag'),
				{ field: 'has_progress', value: true },
				newCondition('language')
			)
		);
		expect(issues.map((i) => i.index)).toEqual([1, 3]);
	});

	it('limits the number of conditions', () => {
		const many = model(
			'all',
			...Array.from({ length: 51 }, () => ({ field: 'has_progress', value: true }) as Condition)
		);
		expect(validateModel(many)).toEqual([{ index: null, message: 'At most 50 conditions.' }]);
	});
});

describe('where a server message points', () => {
	it('finds the condition in the path', () => {
		expect(locateIssue('all[2].kind', 'x is not a format')).toEqual({
			index: 2,
			message: 'x is not a format'
		});
		expect(locateIssue('any[0]', 'bad')).toEqual({ index: 0, message: 'bad' });
	});

	it('is about the whole filter without an index', () => {
		expect(locateIssue('', 'too long')).toEqual({ index: null, message: 'too long' });
		expect(locateIssue(null, 'too long')).toEqual({ index: null, message: 'too long' });
		expect(locateIssue('all', 'must be a list').index).toBeNull();
	});
});

describe('describing a condition', () => {
	it('reads as a phrase', () => {
		const names = { library: (id: number) => (id === 1 ? 'Books' : `#${id}`) };
		expect(describeCondition({ field: 'kind', values: ['epub', 'comic'] })).toBe(
			'Format: EPUB, Comic or manga'
		);
		expect(describeCondition({ field: 'library_id', values: [1, 9] }, names)).toBe(
			'Library: Books, #9'
		);
		expect(describeCondition({ field: 'rating', mode: 'range', min: 8, max: 10 })).toBe(
			'My rating: 4–5 stars'
		);
		expect(describeCondition({ field: 'rating', mode: 'range', min: 7, max: null })).toBe(
			'My rating: 3.5 stars or more'
		);
		expect(describeCondition({ field: 'age_rating', mode: 'max', value: 'Teen' })).toBe(
			'Age rating: up to Teen'
		);
		expect(describeCondition({ field: 'added_at', from: '2026-01-01', to: '' })).toBe(
			'Added to the library: from 2026-01-01'
		);
		expect(describeCondition({ field: 'has_progress', value: true })).toBe('I have started it');
	});
});
